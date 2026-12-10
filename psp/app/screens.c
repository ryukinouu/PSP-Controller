/*
 * What the PSP shows besides the PC's picture: a screen saying what is going on and what to do
 * next, the menu (SELECT + START) and the small frame-rate label. In Raven Suite's look: ink
 * surfaces, the app's pink accent, Atkinson Hyperlegible lettering.
 */
#include <stdio.h>
#include <string.h>
#include "app.h"
#include "assets_gen.h"

typedef enum {
    S_LOAD_FAILED,
    S_STARTING,
    S_WAIT_PROJECTOR,
    S_WAIT_CONNECT,
    S_USB_FAILED,
    S_NO_CABLE,
    S_NO_DRIVER,
    S_NO_PC,
    S_STOPPED,
    S_NO_WINDOW,
    S_CONTROLS,
    S_REFUSED,
    S_WAIT_PICTURE,
    S_PICTURE
} Screen;

static const char *const NAMES[] = {
    "load-failed", "starting", "wait-projector", "wait-connect", "usb-failed", "no-cable",
    "no-driver", "no-pc", "stopped", "no-window", "controls", "refused", "wait-picture", "picture"
};

static uint16_t g_bg[PIC_W * PIC_H];
static int g_bg_ready;

void screens_init(void)
{
    int x, y;

    /* Ink, with a faint glow of the accent low on the right. */
    for (y = 0; y < PIC_H; y++)
        for (x = 0; x < PIC_W; x++) {
            int dx = (x - 400) * 100 / 330, dy = (y - 250) * 100 / 220;
            int d2 = dx * dx + dy * dy, t = 0;
            if (d2 < 10000) {
                t = 10000 - d2;
                t = t * t / 10000 * 36 / 10000;     /* up to 36/256 of the accent              */
            }
            g_bg[y * PIC_W + x] = draw_mix(COL_INK0, COL_ACCENT, t);
        }
    g_bg_ready = 1;
}

static Screen which(const App *a)
{
    if (!a->kmod_loaded)
        return S_LOAD_FAILED;
    switch (a->usb.phase) {
    case PCTLUSB_PHASE_WAIT_PROJECTOR:
        return S_WAIT_PROJECTOR;
    case PCTLUSB_PHASE_WAIT_CONNECT:
        return S_WAIT_CONNECT;
    case PCTLUSB_PHASE_FAILED:
        return S_USB_FAILED;
    case PCTLUSB_PHASE_RUNNING:
        break;
    default:
        return S_STARTING;
    }
    if (!a->pc_connected) {
        if (!(a->usb.usb_state & 0x020))    /* PSP_USB_CABLE_CONNECTED                         */
            return S_NO_CABLE;
        return a->usb.attached ? S_NO_PC : S_NO_DRIVER;
    }
    switch (a->state.state) {
    case PCTL_STATE_CONTROLS:
        return S_CONTROLS;
    case PCTL_STATE_PICTURE:
        return a->have_picture ? S_PICTURE : S_WAIT_PICTURE;
    case PCTL_STATE_NO_WINDOW:
        return S_NO_WINDOW;
    case PCTL_STATE_REFUSED:
        return S_REFUSED;
    default:
        return S_STOPPED;
    }
}

const char *screen_name(const App *a, uint32_t now)
{
    (void)now;
    return NAMES[which(a)];
}

/* ---- pieces ------------------------------------------------------------------------------ */

static void chip(Canvas *c, int right, int y, uint16_t dot, const char *text)
{
    int tw = draw_text_width(&font_small, text), w = tw + 30, x = right - w;

    draw_round(c, x, y, w, 22, 11, COL_INK3);
    draw_disc(c, (x + 12) * 16, (y + 11) * 16, 4 * 16, dot);
    draw_text(c, &font_small, x + 21, y + 3, text, COL_TEXT2);
}

static void header(Canvas *c, const App *a)
{
    char text[48];
    uint16_t dot = COL_TEXT3;

    draw_image(c, 18, 16, TILE_SIZE, TILE_SIZE, tile_px, tile_alpha);
    draw_text(c, &font_title, 62, 13, "PSP-Controller", COL_TEXT);
    draw_text(c, &font_small, 63, 36, "Raven Suite \xC2\xB7 " APP_VERSION_TEXT, COL_TEXT3);

    if (a->pc_connected) {
        dot = COL_OK;
        snprintf(text, sizeof(text), "PC connected");
    } else if (a->kmod_loaded && a->usb.phase == PCTLUSB_PHASE_RUNNING && (a->usb.usb_state & 0x020)) {
        dot = a->usb.attached ? COL_WARN : COL_TEXT3;
        snprintf(text, sizeof(text), "%s", a->usb.attached ?
                 (a->usb.speed == PCTL_SPEED_HIGH ? "USB 2.0" : "USB 1.1") : "Cable in");
    } else {
        snprintf(text, sizeof(text), "No cable");
    }
    chip(c, 462, 22, dot, text);
}

/* The card's mark: a ring in the state's colour, with a dot that breathes while waiting. */
static void mark(Canvas *c, int cx, int cy, uint16_t colour, int waiting, uint32_t now)
{
    draw_disc(c, cx * 16, cy * 16, 22 * 16, draw_mix(COL_INK2, colour, 40));
    draw_ring(c, cx * 16, cy * 16, 22 * 16, 28, draw_mix(COL_INK2, colour, 140));
    if (waiting) {
        int phase = (int)((now / 4000) % 512), t = phase < 256 ? phase : 511 - phase;
        draw_disc(c, cx * 16, cy * 16, (5 * 16) + t / 8, draw_mix(COL_INK2, colour, 120 + t / 2));
    } else {
        draw_disc(c, cx * 16, cy * 16, 7 * 16, colour);
    }
}

static void footer(Canvas *c, const App *a)
{
    int x = 18, y = 240;
    char text[32];

    x += draw_keycap(c, &font_small, x, y, "SELECT") + 4;
    x = draw_text(c, &font_small, x, y + 2, "+", COL_TEXT3) + 4;
    x += draw_keycap(c, &font_small, x, y, "START") + 6;
    x = draw_text(c, &font_small, x, y + 2, "Menu", COL_TEXT3) + 16;
    x += draw_keycap(c, &font_small, x, y, "HOME") + 6;
    draw_text(c, &font_small, x, y + 2, "Quit", COL_TEXT3);
    if (a->battery >= 0) {
        snprintf(text, sizeof(text), a->charging ? "Battery %d%%, charging" : "Battery %d%%", a->battery);
        draw_text(c, &font_small, 462 - draw_text_width(&font_small, text), y + 2, text, COL_TEXT3);
    }
}

/* ---- the status screen ------------------------------------------------------------------- */

void screen_status(Canvas *c, const App *a, uint32_t now)
{
    char head[96], body[320], extra[160];
    uint16_t colour = COL_ACCENT;
    int waiting = 1, y, lines;
    Screen s = which(a);

    if (!g_bg_ready)
        screens_init();
    for (y = 0; y < PIC_H; y++)
        memcpy(c->px + y * c->stride, g_bg + y * PIC_W, PIC_W * 2);

    extra[0] = '\0';
    switch (s) {
    case S_LOAD_FAILED:
        colour = COL_DANGER;
        waiting = 0;
        snprintf(head, sizeof(head), "The USB part did not start");
        snprintf(body, sizeof(body), "pctlusb.prx could not be loaded (error 0x%08X). Copy the whole "
                 "PSPController folder to PSP/GAME again. PSP-Controller needs a custom firmware such "
                 "as ARK-4.", (unsigned)a->kmod_error);
        break;
    case S_STARTING:
        snprintf(head, sizeof(head), "Starting USB\xE2\x80\xA6");
        snprintf(body, sizeof(body), "This takes a moment.");
        break;
    case S_WAIT_PROJECTOR:
        snprintf(head, sizeof(head), "Starting USB\xE2\x80\xA6");
        snprintf(body, sizeof(body), "PSP-Projector's plugin is loaded and is bringing up its own USB "
                 "connection. PSP-Controller takes over once it is done, and gives it back when you quit.");
        break;
    case S_WAIT_CONNECT:
        snprintf(head, sizeof(head), "Starting USB\xE2\x80\xA6");
        snprintf(body, sizeof(body), "PSP-Connect's plugin is loaded and is bringing up its own USB "
                 "connection, which can take up to 25 seconds. PSP-Controller takes over once it is done.");
        break;
    case S_USB_FAILED:
        colour = COL_DANGER;
        waiting = 0;
        snprintf(head, sizeof(head), "USB could not be started");
        snprintf(body, sizeof(body), "%s failed (0x%08X). Another plugin may hold the PSP's USB "
                 "connection: turn it off in SEPLUGINS/PLUGINS.TXT and start PSP-Controller again.",
                 a->usb.error_where[0] ? a->usb.error_where : "Starting", (unsigned)a->usb.error);
        break;
    case S_NO_CABLE:
        snprintf(head, sizeof(head), "Connect the USB cable");
        snprintf(body, sizeof(body), "Connect the PSP to your PC with its USB cable, then start "
                 "PSP-Controller on the PC.");
        break;
    case S_NO_DRIVER:
        snprintf(head, sizeof(head), "Start PSP-Controller on your PC");
        snprintf(body, sizeof(body), "The cable is in. The first time, Windows sets the PSP up by itself, "
                 "which can take a moment; PSP-Controller on the PC helps if it does not.");
        break;
    case S_NO_PC:
        snprintf(head, sizeof(head), "Start PSP-Controller on your PC");
        snprintf(body, sizeof(body), "The PSP is ready. PSP-Controller on the PC finds it by itself.");
        break;
    case S_STOPPED:
        colour = COL_OK;
        waiting = 0;
        snprintf(head, sizeof(head), "Connected to the PC");
        snprintf(body, sizeof(body), "Press Start in PSP-Controller on the PC to play with this PSP.");
        break;
    case S_NO_WINDOW:
        colour = COL_WARN;
        snprintf(head, sizeof(head), "Choose the game's window");
        snprintf(body, sizeof(body), "On the PC, pick the game's window in PSP-Controller to see it "
                 "here. Your buttons already go to the game in front.");
        break;
    case S_CONTROLS:
        colour = COL_OK;
        waiting = 0;
        snprintf(head, sizeof(head), "Your buttons go to the PC");
        snprintf(body, sizeof(body), "The picture stays on the PC: this profile does not send it. To save "
                 "battery, turn the screen off in the menu (SELECT + START).");
        break;
    case S_REFUSED:
        colour = COL_DANGER;
        waiting = 0;
        snprintf(head, sizeof(head), "Another app has the PSP");
        snprintf(body, sizeof(body), "PSP-Projector or PSP-Connect is running on the PC. Close it there, "
                 "and PSP-Controller carries on by itself.");
        break;
    case S_WAIT_PICTURE:
    case S_PICTURE:
        colour = COL_OK;
        snprintf(head, sizeof(head), "Waiting for the picture\xE2\x80\xA6");
        snprintf(body, sizeof(body), "The PC is sending the game's window.");
        break;
    }
    if (a->pc_connected && s >= S_STOPPED) {
        const char *target = a->state.target[0] ? a->state.target : "the window in front";
        if (!a->state.profile[0] || strcmp(a->state.profile, target) == 0)
            snprintf(extra, sizeof(extra), "%s", target);
        else
            snprintf(extra, sizeof(extra), "%s \xC2\xB7 %s", a->state.profile, target);
    }

    header(c, a);
    draw_round(c, 18, 64, 444, 160, 16, COL_INK4);
    draw_round(c, 19, 65, 442, 158, 15, COL_INK2);
    mark(c, 58, 104, colour, waiting, now);
    draw_text_fit(c, &font_title, 96, 82, 352, head, COL_TEXT);
    lines = draw_text_wrap(c, &font_body, 96, 114, 350, 20, 4, body, COL_TEXT2);
    y = 114 + lines * 20 + 6;
    if (a->pc_connected && a->state.note[0] && y < 204) {
        lines = draw_text_wrap(c, &font_small, 96, y, 350, 16, 2, a->state.note, COL_WARN);
        y += lines * 16;
    }
    if (!extra[0] && (a->usb.takeover & PCTL_TAKEOVER_PROJECTOR))
        snprintf(extra, sizeof(extra), "PSP-Projector's plugin waits while PSP-Controller runs.");
    else if (!extra[0] && (a->usb.takeover & PCTL_TAKEOVER_CONNECT))
        snprintf(extra, sizeof(extra), "PSP-Connect's plugin waits while PSP-Controller runs.");
    if (extra[0] && y < 210)
        draw_text_fit(c, &font_small, 96, 200, 350, extra, COL_TEXT3);
    footer(c, a);
}

/* ---- the menu ---------------------------------------------------------------------------- */

void screen_menu(Canvas *c, const App *a)
{
    static const char *const items[MENU_COUNT] = {
        "Back to the game", "Turn the screen off", "Show the frame rate", "Quit PSP-Controller"
    };
    char line[96];
    int i, x = 90, y = 10, w = 300;

    draw_blend(c, 0, 0, PIC_W, PIC_H, COL_BLACK, 150);
    draw_round(c, x, y, w, 252, 16, COL_INK4);
    draw_round(c, x + 1, y + 1, w - 2, 250, 15, COL_INK2);
    draw_image(c, x + 16, y + 14, TILE_SIZE, TILE_SIZE, tile_px, tile_alpha);
    draw_text(c, &font_bold, x + 58, y + 14, "PSP-Controller", COL_TEXT);
    if (a->pc_connected)
        snprintf(line, sizeof(line), "%s \xC2\xB7 USB %s", a->state.profile[0] ? a->state.profile : "Connected",
                 a->usb.speed == PCTL_SPEED_HIGH ? "2.0" : "1.1");
    else
        snprintf(line, sizeof(line), "Not connected to the PC");
    draw_text_fit(c, &font_small, x + 58, y + 32, w - 74, line, COL_TEXT3);

    if (a->state.state == PCTL_STATE_PICTURE && a->pc_connected)
        snprintf(line, sizeof(line), "Picture %u.%u fps%s", (unsigned)(a->fps_x10 / 10), (unsigned)(a->fps_x10 % 10),
                 (a->state.flags & PCTL_STATEF_SOUND) ? " \xC2\xB7 sound on" : "");
    else
        snprintf(line, sizeof(line), "No picture from the PC");
    draw_text_fit(c, &font_small, x + 18, y + 56, w - 36, line, COL_TEXT2);
    if (a->latency_samples)
        snprintf(line, sizeof(line), "Button to picture: %u ms (%u presses)", (unsigned)a->latency_ms,
                 (unsigned)a->latency_samples);
    else
        snprintf(line, sizeof(line), "Button to picture: run the test from the PC");
    draw_text_fit(c, &font_small, x + 18, y + 72, w - 36, line, COL_TEXT2);
    if (a->battery >= 0)
        snprintf(line, sizeof(line), "Battery %d%%%s", a->battery, a->charging ? ", charging" : "");
    else
        snprintf(line, sizeof(line), "Battery: unknown");
    draw_text_fit(c, &font_small, x + 18, y + 88, w - 36, line, COL_TEXT2);
    draw_rect(c, x + 16, y + 110, w - 32, 1, COL_INK4);

    for (i = 0; i < MENU_COUNT; i++) {
        int iy = y + 118 + i * 25;
        const char *label = items[i];
        if (i == MENU_SCREEN && a->backlight_off)
            label = "Turn the screen on";
        if (i == a->menu_sel)
            draw_round(c, x + 12, iy, w - 24, 22, 8, draw_mix(COL_INK2, COL_ACCENT, 70));
        draw_text(c, &font_body, x + 22, iy + 1, label, i == a->menu_sel ? COL_TEXT : COL_TEXT2);
        if (i == MENU_RATE)
            draw_text(c, &font_small, x + w - 46, iy + 3, a->show_rate ? "On" : "Off", COL_TEXT3);
    }
    draw_rect(c, x + 16, y + 222, w - 32, 1, COL_INK4);
    draw_button(c, x + 18, y + 230, 15, BTN_CROSS);
    draw_text(c, &font_small, x + 38, y + 229, "Choose", COL_TEXT3);
    draw_button(c, x + 96, y + 230, 15, BTN_CIRCLE);
    draw_text(c, &font_small, x + 116, y + 229, "Back", COL_TEXT3);
}

void screen_rate(Canvas *c, const App *a)
{
    char text[48];
    int w;

    if (a->latency_samples)
        snprintf(text, sizeof(text), "%u.%u fps \xC2\xB7 %u ms", (unsigned)(a->fps_x10 / 10),
                 (unsigned)(a->fps_x10 % 10), (unsigned)a->latency_ms);
    else
        snprintf(text, sizeof(text), "%u.%u fps", (unsigned)(a->fps_x10 / 10), (unsigned)(a->fps_x10 % 10));
    w = draw_text_width(&font_small, text) + 16;
    draw_round_blend(c, PIC_W - w - 6, 6, w, 20, 10, COL_INK0, 200);
    draw_text(c, &font_small, PIC_W - w + 2, 8, text, COL_TEXT2);
}
