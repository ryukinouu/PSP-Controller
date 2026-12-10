/*
 * The screen tour for tests. See shots.h. The "picture" screens show a made-up game scene that
 * goes through the same frame decoder as the PC's pictures (encoded here as a key frame).
 */
#include <pspkernel.h>
#include <pspiofilemgr.h>
#include <string.h>
#include <stdio.h>
#include "../common/pctl_frame.h"
#include "app.h"
#include "link.h"
#include "video.h"
#include "shots.h"

static uint8_t g_payload[PCTL_FRAME_HDR_SIZE + PCTL_TILES * 516];
static int g_log = -1;
static int g_shot;

int shots_wanted(const char *dir)
{
    char path[300];
    SceUID fd;

    snprintf(path, sizeof(path), "%sautotest.txt", dir);
    fd = sceIoOpen(path, PSP_O_RDONLY, 0);
    if (fd < 0)
        return 0;
    sceIoClose(fd);
    return 1;
}

static void put16(uint8_t *p, uint32_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); }
static void put32(uint8_t *p, uint32_t v) { put16(p, v); put16(p + 2, v >> 16); }

static int save_bmp(const char *path, const uint16_t *px, int stride)
{
    static uint8_t row[PIC_W * 3];
    uint8_t head[54];
    SceUID fd;
    int x, y;

    memset(head, 0, sizeof(head));
    head[0] = 'B';
    head[1] = 'M';
    put32(head + 2, 54 + PIC_W * 3 * PIC_H);
    put32(head + 10, 54);
    put32(head + 14, 40);
    put32(head + 18, PIC_W);
    put32(head + 22, PIC_H);
    put16(head + 26, 1);
    put16(head + 28, 24);
    put32(head + 34, PIC_W * 3 * PIC_H);
    fd = sceIoOpen(path, PSP_O_WRONLY | PSP_O_CREAT | PSP_O_TRUNC, 0777);
    if (fd < 0)
        return 0;
    sceIoWrite(fd, head, sizeof(head));
    for (y = PIC_H - 1; y >= 0; y--) {
        for (x = 0; x < PIC_W; x++) {
            uint16_t p = px[y * stride + x];
            /* BMP rows are blue, green, red; the PSP keeps red in the low five bits. */
            row[x * 3 + 0] = (uint8_t)(((p >> 11) * 527 + 23) >> 6);
            row[x * 3 + 1] = (uint8_t)((((p >> 5) & 63) * 259 + 33) >> 6);
            row[x * 3 + 2] = (uint8_t)(((p & 31) * 527 + 23) >> 6);
        }
        sceIoWrite(fd, row, sizeof(row));
    }
    sceIoClose(fd);
    return 1;
}

static void note(const char *line)
{
    if (g_log >= 0) {
        sceIoWrite(g_log, line, strlen(line));
        sceIoWrite(g_log, "\n", 1);
    }
}

/* Shows the picture for a moment and saves it. While it is on the screen, showing.txt holds its
   number: the tour's script (tools/run_in_ppsspp.py) then takes PPSSPP's own picture of its
   window, to check that the screen shows what the app drew, colours included. */
static void shot(const char *dir, const char *name, const uint16_t *px)
{
    char path[300], number[8];
    SceUID fd;
    int n;

    video_show(px);
    snprintf(path, sizeof(path), "%sshots/showing.txt", dir);
    fd = sceIoOpen(path, PSP_O_WRONLY | PSP_O_CREAT | PSP_O_TRUNC, 0777);
    if (fd >= 0) {
        n = snprintf(number, sizeof(number), "%02d\n", g_shot + 1);
        sceIoWrite(fd, number, n);
        sceIoClose(fd);
    }
    sceKernelDelayThread(700 * 1000);
    snprintf(path, sizeof(path), "%sshots/%02d-%s.bmp", dir, ++g_shot, name);
    save_bmp(path, px, PIC_STRIDE);
    snprintf(path, sizeof(path), "%02d-%s", g_shot, name);
    note(path);
}

/* A made-up game scene, 16:9 pixel art: sky, hills, a path, a little house and a party. */
static void scene(Canvas *c)
{
    int x, y;

    for (y = 0; y < PIC_H; y++)
        draw_rect(c, 0, y, PIC_W, 1, draw_mix(RGB(0x3a6ea5), RGB(0xa7d3f0), y * 256 / 150));
    for (x = 0; x < PIC_W; x += 4) {
        int h = 150 + ((x * 7) % 23) - ((x / 40) % 3) * 6;
        draw_rect(c, x, h, 4, PIC_H - h, RGB(0x4f8a3c));
        draw_rect(c, x, h, 4, 4, RGB(0x6fb24f));
    }
    draw_rect(c, 0, 200, PIC_W, 72, RGB(0x3c6b2e));
    draw_rect(c, 180, 196, 120, 76, RGB(0xc8a46a));
    for (y = 200; y < PIC_H; y += 8)
        for (x = 184 + (y % 16); x < 296; x += 16)
            draw_rect(c, x, y, 4, 4, RGB(0xb08a52));
    draw_rect(c, 60, 120, 72, 56, RGB(0x8c5a3c));
    draw_rect(c, 52, 104, 88, 20, RGB(0xa23b3b));
    draw_rect(c, 88, 148, 16, 28, RGB(0x4a2c1c));
    draw_rect(c, 68, 132, 12, 12, RGB(0xf2d27a));
    draw_rect(c, 112, 132, 12, 12, RGB(0xf2d27a));
    draw_rect(c, 380, 40, 24, 24, RGB(0xfff3c4));
    for (x = 0; x < 3; x++) {
        int px0 = 220 + x * 20;
        draw_rect(c, px0, 214, 12, 12, x == 0 ? RGB(0xe0b090) : RGB(0xd8a07c));
        draw_rect(c, px0, 210, 12, 6, x == 0 ? RGB(0x6a3a1a) : x == 1 ? RGB(0xd0d040) : RGB(0x303030));
        draw_rect(c, px0, 226, 12, 14, x == 0 ? RGB(0x2f5fa0) : x == 1 ? RGB(0x9a3030) : RGB(0x506050));
    }
    draw_round(c, 16, 214, 160, 46, 6, RGB(0x1a1f3a));
    draw_rect(c, 18, 216, 156, 1, RGB(0xc8d0ff));
    draw_rect(c, 26, 226, 8, 8, RGB(0xffffff));
    draw_rect(c, 40, 226, 96, 8, RGB(0xc8d0ff));
    draw_rect(c, 40, 242, 64, 8, RGB(0x8890c0));
}

/* Encodes `px` as a key frame: a FILL record for one-colour tiles, RAW for the others. */
static uint32_t encode_key(const uint16_t *px, int stride)
{
    uint8_t *p = g_payload + PCTL_FRAME_HDR_SIZE;
    int t, tiles = 0;

    for (t = 0; t < PCTL_TILES; t++) {
        int tx = (t % PCTL_TILES_X) * PCTL_TILE, ty = (t / PCTL_TILES_X) * PCTL_TILE;
        int x, y, rows = ty + PCTL_TILE > PIC_H ? PIC_H - ty : PCTL_TILE, same = 1;
        uint16_t first = px[ty * stride + tx];

        for (y = 0; y < rows && same; y++)
            for (x = 0; x < PCTL_TILE; x++)
                if (px[(ty + y) * stride + tx + x] != first) {
                    same = 0;
                    break;
                }
        put16(p, (uint32_t)t);
        p[3] = 0;
        if (same && rows == PCTL_TILE) {
            p[2] = PCTL_TILE_FILL;
            put16(p + 4, first);
            put16(p + 6, 0);
            p += 8;
        } else {
            p[2] = PCTL_TILE_RAW;
            p += 4;
            for (y = 0; y < PCTL_TILE; y++)
                for (x = 0; x < PCTL_TILE; x++) {
                    uint16_t v = ty + y < PIC_H ? px[(ty + y) * stride + tx + x] : 0;
                    put16(p, v);
                    p += 2;
                }
        }
        tiles++;
    }
    memset(g_payload, 0, PCTL_FRAME_HDR_SIZE);
    put32(g_payload + 0, 1);
    put16(g_payload + 12, PIC_W);
    put16(g_payload + 14, PIC_H);
    put16(g_payload + 16, (uint32_t)tiles);
    g_payload[18] = PCTL_PIXEL_PSP5650;
    g_payload[19] = PCTL_FRAMEF_KEY;
    return (uint32_t)(p - g_payload);
}

static void connected(const char *profile, const char *target, int state)
{
    g_app.kmod_loaded = 1;
    g_app.usb.phase = PCTLUSB_PHASE_RUNNING;
    g_app.usb.usb_state = 0x222;
    g_app.usb.attached = 1;
    g_app.usb.speed = PCTL_SPEED_HIGH;
    g_app.pc_connected = 1;
    memset(&g_app.state, 0, sizeof(g_app.state));
    g_app.state.state = (uint8_t)state;
    snprintf(g_app.state.profile, sizeof(g_app.state.profile), "%s", profile);
    snprintf(g_app.state.target, sizeof(g_app.state.target), "%s", target);
}

void shots_tour(const char *dir, uint16_t *compose)
{
    char path[300], line[96];
    Canvas c = { compose, PIC_STRIDE, PIC_W, PIC_H };
    Canvas pic = { g_picture, PIC_STRIDE, PIC_W, PIC_H };
    uint32_t now = 2000000, length;
    pctl_frame_info info;
    int r, y;
    SceUID fd;

    snprintf(path, sizeof(path), "%sshots", dir);
    sceIoMkdir(path, 0777);
    snprintf(path, sizeof(path), "%sshots/states.txt", dir);
    g_log = sceIoOpen(path, PSP_O_WRONLY | PSP_O_CREAT | PSP_O_TRUNC, 0777);
    g_app.battery = 84;

    /* Each status screen, in the order a player meets them. */
    g_app.kmod_loaded = 0;
    g_app.kmod_error = (int)0x8002013C;
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    g_app.kmod_loaded = 1;
    g_app.usb.phase = PCTLUSB_PHASE_WAIT_CONNECT;
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    g_app.usb.phase = PCTLUSB_PHASE_FAILED;
    g_app.usb.error = (int)0x80243002;
    snprintf(g_app.usb.error_where, sizeof(g_app.usb.error_where), "sceUsbActivate");
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    g_app.usb.phase = PCTLUSB_PHASE_RUNNING;
    g_app.usb.usb_state = 0x200;
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    g_app.usb.usb_state = 0x220;
    g_app.usb.takeover = PCTL_TAKEOVER_PROJECTOR;
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    g_app.usb.usb_state = 0x222;
    g_app.usb.attached = 1;
    g_app.usb.takeover = 0;
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    connected("Keyboard: WASD", "", PCTL_STATE_STOPPED);
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    connected("Keyboard: WASD", "", PCTL_STATE_NO_WINDOW);
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    connected("Mouse", "Notepad", PCTL_STATE_CONTROLS);
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    connected("Keyboard: WASD", "Starfall Tactics", PCTL_STATE_REFUSED);
    screen_status(&c, &g_app, now);
    shot(dir, screen_name(&g_app, now), compose);

    /* The PC's picture: a scene encoded as a key frame and put through the frame decoder. */
    scene(&c);
    length = encode_key(compose, PIC_STRIDE);
    memset(g_picture, 0, sizeof(g_picture));
    r = pctl_frame_apply(g_picture, PIC_STRIDE, g_payload, length, &info);
    for (y = 0; y < PIC_H && r == PCTL_FRAME_OK; y++)
        if (memcmp(g_picture + y * PIC_STRIDE, compose + y * PIC_STRIDE, PIC_W * 2) != 0)
            r = 1;
    snprintf(line, sizeof(line), "decoder %s (%u bytes, %u tiles)", r == PCTL_FRAME_OK ? "ok" : "FAILED",
             (unsigned)length, (unsigned)info.tiles);
    note(line);
    (void)pic;

    connected("Keyboard: WASD", "Starfall Tactics", PCTL_STATE_PICTURE);
    g_app.state.flags = PCTL_STATEF_SOUND;
    g_app.have_picture = 1;
    shot(dir, "picture", g_picture);

    g_app.fps_x10 = 598;
    g_app.latency_ms = 41;
    g_app.latency_samples = 8;
    memcpy(compose, g_picture, sizeof(g_picture));
    screen_rate(&c, &g_app);
    shot(dir, "picture-rate", compose);

    memcpy(compose, g_picture, sizeof(g_picture));
    g_app.menu_sel = MENU_SCREEN;
    screen_menu(&c, &g_app);
    shot(dir, "menu", compose);

    if (g_log >= 0)
        sceIoClose(g_log);
    snprintf(path, sizeof(path), "%sshots/done.txt", dir);
    fd = sceIoOpen(path, PSP_O_WRONLY | PSP_O_CREAT | PSP_O_TRUNC, 0777);
    if (fd >= 0) {
        sceIoWrite(fd, "done\n", 5);
        sceIoClose(fd);
    }
}
