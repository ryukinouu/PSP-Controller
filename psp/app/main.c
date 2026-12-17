/*
 * PSP-Controller on the PSP: the PSP's buttons for a game on the PC, and the game's picture
 * and sound on the PSP. This file starts everything and draws; see app.h for the threads.
 */
#include <pspkernel.h>
#include <pspdisplay.h>
#include <psppower.h>
#include <string.h>
#include <stdio.h>
#include "app.h"
#include "link.h"
#include "video.h"
#include "audio.h"
#include "shots.h"

PSP_MODULE_INFO("PSPController", PSP_MODULE_USER, 0, 1);
PSP_MAIN_THREAD_ATTR(PSP_THREAD_ATTR_USER | PSP_THREAD_ATTR_VFPU);
PSP_HEAP_SIZE_KB(4096);

App g_app;

/* KUBridge (in custom firmware such as ARK-4) loads a kernel module for a user-mode app.
   Declared here, imported in kubridge.S. */
SceUID kuKernelLoadModule(const char *path, int flags, SceKernelLMOption *option);

static uint16_t __attribute__((aligned(64))) g_compose[PIC_STRIDE * PIC_H];
static char g_dir[256];

uint32_t now_us(void)
{
    return (uint32_t)sceKernelGetSystemTimeLow();
}

/* ---- quitting ---------------------------------------------------------------------------- */

static int exit_callback(int arg1, int arg2, void *common)
{
    (void)arg1; (void)arg2; (void)common;
    g_app.quit = 1;
    return 0;
}

static int callback_thread(SceSize args, void *argp)
{
    int cb;

    (void)args; (void)argp;
    cb = sceKernelCreateCallback("PSPControllerExit", exit_callback, NULL);
    sceKernelRegisterExitCallback(cb);
    sceKernelSleepThreadCB();
    return 0;
}

static SceUID start_thread(const char *name, SceKernelThreadEntry entry, int priority, int stack)
{
    SceUID t = sceKernelCreateThread(name, entry, priority, stack, PSP_THREAD_ATTR_USER, NULL);

    if (t >= 0)
        sceKernelStartThread(t, 0, NULL);
    return t;
}

/* ---- the USB part ------------------------------------------------------------------------ */

static int load_kmod(void)
{
    char path[300];
    SceUID mod;
    int status = 0, r;

    snprintf(path, sizeof(path), "%spctlusb.prx", g_dir);
    mod = kuKernelLoadModule(path, 0, NULL);
    if (mod < 0)
        mod = sceKernelLoadModule(path, 0, NULL);
    if (mod < 0)
        return mod;
    r = sceKernelStartModule(mod, 0, NULL, &status, NULL);
    if (r < 0)
        return r;
    return 0;
}

/* ---- drawing ----------------------------------------------------------------------------- */

static Canvas compose_canvas(void)
{
    Canvas c;

    c.px = g_compose;
    c.stride = PIC_STRIDE;
    c.w = PIC_W;
    c.h = PIC_H;
    return c;
}

static int showing_picture(void)
{
    return g_app.pc_connected && g_app.state.state == PCTL_STATE_PICTURE && g_app.have_picture;
}

/* The PC's newest picture, with the menu or the frame rate on it if they are open. */
static void draw_picture(void)
{
    uint32_t t0, frame, when;
    Canvas c;

    if (!link_wait_picture(g_app.menu_open ? 16 * 1000 : 50 * 1000) && !g_app.menu_open)
        return;                 /* nothing new                                                 */
    t0 = now_us();
    video_wait_free();
    if (g_app.menu_open || g_app.show_rate) {
        int y;
        link_lock_picture();
        frame = g_app.frame_received;
        for (y = 0; y < PIC_H; y++)
            memcpy(g_compose + y * PIC_STRIDE, g_picture + y * PIC_STRIDE, PIC_W * 2);
        link_unlock_picture();
        c = compose_canvas();
        if (g_app.menu_open)
            screen_menu(&c, &g_app);
        else
            screen_rate(&c, &g_app);
        video_copy(g_compose);
    } else {
        link_lock_picture();
        frame = g_app.frame_received;
        video_copy(g_picture);
        link_unlock_picture();
    }
    when = video_swap();
    g_app.draw_us = (g_app.draw_us * 7 + (now_us() - t0)) / 8;
    if (frame != g_app.frame_drawn) {
        g_app.frames_shown++;
        link_shown(frame, when);
    }
}

static void draw_status(uint32_t now)
{
    Canvas c = compose_canvas();

    screen_status(&c, &g_app, now);
    if (g_app.menu_open)
        screen_menu(&c, &g_app);
    video_show(g_compose);
}

/* ---- once a second ----------------------------------------------------------------------- */

static void each_second(uint32_t now, uint32_t *last, uint32_t *shown_before)
{
    uint32_t dt = now - *last;

    if (dt < 1000000)
        return;
    g_app.fps_x10 = (uint32_t)((uint64_t)(g_app.frames_shown - *shown_before) * 10000000u / dt);
    *shown_before = g_app.frames_shown;
    *last = now;
    if (scePowerIsBatteryExist()) {
        g_app.battery = scePowerGetBatteryLifePercent();
        g_app.charging = scePowerIsBatteryCharging() == 1;
    } else {
        g_app.battery = -1;
        g_app.charging = 0;
    }
    link_send_stats();
}

/* ---- main -------------------------------------------------------------------------------- */

int main(int argc, char *argv[])
{
    uint32_t last_second, shown_before = 0, last_status = 0;
    char *slash;
    int r;

    memset(&g_app, 0, sizeof(g_app));
    g_app.battery = -1;
    if (argc > 0 && argv[0]) {
        snprintf(g_dir, sizeof(g_dir), "%s", argv[0]);
        slash = strrchr(g_dir, '/');
        if (slash)
            slash[1] = '\0';
        else
            g_dir[0] = '\0';
    }

    start_thread("PSPControllerCallbacks", callback_thread, 0x11, 0x1000);
    scePowerSetClockFrequency(333, 333, 166);   /* the frames are decoded on the CPU          */
    video_init();
    screens_init();
    audio_init();
    link_init();

    if (shots_wanted(g_dir)) {
        shots_tour(g_dir, g_compose);
        sceKernelExitGame();
        return 0;
    }

    r = load_kmod();
    if (r < 0) {
        g_app.kmod_error = r;
    } else {
        g_app.kmod_loaded = 1;
        r = pctlStart();
        if (r < 0)
            g_app.kmod_error = r;
        g_app.usb.size = sizeof(g_app.usb);
        pctlGetStatus(&g_app.usb);
        start_thread("PSPControllerInput", input_thread, 0x11, 0x4000);
        start_thread("PSPControllerAudio", audio_thread, 0x12, 0x2000);
        start_thread("PSPControllerLink", link_rx_thread, 0x14, 0x4000);
    }
    if (!g_app.kmod_loaded)
        start_thread("PSPControllerInput", input_thread, 0x11, 0x4000);  /* for the menu       */

    last_second = now_us();
    while (!g_app.quit) {
        uint32_t now = now_us();

        if (g_app.kmod_loaded) {
            int was_attached = g_app.usb.attached;
            pctlGetStatus(&g_app.usb);
            if (was_attached && !g_app.usb.attached)
                link_lost();
        }
        each_second(now, &last_second, &shown_before);

        if (g_app.backlight_off && !g_app.menu_open) {
            /* Nobody sees the screen: keep it up to date now and then only. */
            if (showing_picture())
                draw_picture();
            else
                sceKernelDelayThread(50 * 1000);
            continue;
        }
        if (showing_picture()) {
            draw_picture();
        } else if (now - last_status >= 33000 || g_app.menu_open) {
            last_status = now;
            draw_status(now);
        } else {
            sceKernelDelayThread(5000);
        }
    }

    /* Leave the PSP as it was: the screen on, the USB port to whoever had it. */
    if (g_app.kmod_loaded) {
        pctlSetBacklight(1);
        pctlRecvCancel();
        pctlStop();
    }
    sceKernelDelayThread(100 * 1000);
    sceKernelExitGame();
    return 0;
}
