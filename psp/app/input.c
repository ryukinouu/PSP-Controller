/*
 * Reading the buttons and the analog stick 180 times a second (the PSP's fastest) and sending
 * them to the PC: at once when something changed, and every 50 ms anyway, so a message lost
 * on the way is made good soon. While the menu is open the buttons drive the menu, and the PC
 * is told to let go of everything.
 */
#include <pspkernel.h>
#include <pspctrl.h>
#include <string.h>
#include "link.h"

#define HEARTBEAT_US    50000
#define STICK_STEP      3           /* the stick moved this far: send it                       */
#define SYS_HOME        0x00010000
#define SYS_SCREEN      0x00400000

static InputFilter g_filter;

static int stick_moved(int a, int b)
{
    int d = a - b;
    return d >= STICK_STEP || d <= -STICK_STEP;
}

void menu_close(void)
{
    g_app.menu_open = 0;
    filter_set_menu(&g_filter, 0);
}

static void backlight(int on)
{
    if (!g_app.kmod_loaded || on == !g_app.backlight_off)
        return;
    if (pctlSetBacklight(on) >= 0)
        g_app.backlight_off = !on;
}

void menu_choose(int item)
{
    switch (item) {
    case MENU_BACK:
        menu_close();
        break;
    case MENU_SCREEN:
        if (g_app.backlight_off) {
            backlight(1);
        } else {
            backlight(0);
            menu_close();       /* back to the game, in the dark                               */
        }
        break;
    case MENU_RATE:
        g_app.show_rate = !g_app.show_rate;
        break;
    case MENU_QUIT:
        g_app.quit = 1;
        break;
    default:
        break;
    }
}

static void menu_buttons(uint32_t pressed)
{
    if (pressed & PCTL_BTN_UP)
        g_app.menu_sel = (g_app.menu_sel + MENU_COUNT - 1) % MENU_COUNT;
    if (pressed & PCTL_BTN_DOWN)
        g_app.menu_sel = (g_app.menu_sel + 1) % MENU_COUNT;
    if (pressed & PCTL_BTN_CROSS)
        menu_choose(g_app.menu_sel);
    else if (pressed & PCTL_BTN_CIRCLE)
        menu_close();
}

int input_thread(SceSize args, void *argp)
{
    SceCtrlData pad;
    pctl_input msg, last;
    uint32_t last_sent = 0, sys_prev = 0;

    (void)args; (void)argp;
    filter_reset(&g_filter);
    memset(&last, 0, sizeof(last));
    last.lx = last.ly = 128;
    sceCtrlSetSamplingCycle(5555);              /* 180 samples a second                        */
    sceCtrlSetSamplingMode(PSP_CTRL_MODE_ANALOG);

    while (!g_app.quit) {
        FilterOut f;
        uint32_t now, sys = 0, raw;
        int changed;

        /* Blocks until the next sample: no busy waiting. */
        if (sceCtrlReadBufferPositive(&pad, 1) < 0) {
            sceKernelDelayThread(5555);
            continue;
        }
        now = now_us();
        raw = pad.Buttons & PCTL_BTN_ALL;
        g_app.buttons_raw = raw;

        /* HOME and the screen button: the system's own. Light the screen up for them. */
        if (g_app.kmod_loaded)
            sys = pctlSystemButtons();
        if ((sys & ~sys_prev & (SYS_HOME | SYS_SCREEN)) && g_app.backlight_off)
            backlight(1);
        sys_prev = sys;

        f = filter_step(&g_filter, raw);
        if (f.menu_changed) {
            g_app.menu_open = g_filter.menu;
            g_app.menu_sel = MENU_BACK;
            if (g_app.menu_open && g_app.backlight_off)
                backlight(1);
        } else if (g_app.menu_open) {
            menu_buttons(f.pressed);
        } else if (g_app.backlight_off && f.pressed) {
            /* The screen stays off while playing; nothing to do. */
        }

        /* The latency test times a press of CROSS. */
        if ((f.downs & PCTL_BTN_CROSS) && (g_app.state.flags & PCTL_STATEF_LATENCY)) {
            g_app.press_us = now;
            g_app.press_waiting = 1;
        }

        memset(&msg, 0, sizeof(msg));
        msg.psp_time_us = now;
        msg.frame_shown = g_app.frame_drawn;
        if (g_app.menu_open) {
            msg.flags |= PCTL_INPUTF_MENU;
            msg.lx = msg.ly = 128;
        } else {
            msg.buttons = f.buttons;
            msg.downs = f.downs;
            msg.lx = pad.Lx;
            msg.ly = pad.Ly;
        }
        if (g_app.need_key)
            msg.flags |= PCTL_INPUTF_KEYFRAME;

        changed = msg.buttons != last.buttons || msg.downs != 0 || msg.flags != last.flags ||
                  stick_moved(msg.lx, last.lx) || stick_moved(msg.ly, last.ly);
        if (!changed && now - last_sent < HEARTBEAT_US)
            continue;
        if (!changed)
            msg.flags |= PCTL_INPUTF_HEARTBEAT;
        msg.seq = ++g_app.input_seq;
        if (g_app.pc_connected)
            pctlPostInput(&msg);
        last = msg;
        last.flags &= ~PCTL_INPUTF_HEARTBEAT;
        last_sent = now;
    }
    return 0;
}
