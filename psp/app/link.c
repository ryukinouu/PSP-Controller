/*
 * Receiving from the PC. Two buffers are handed to the USB part in turn, so one fills while
 * the other's message is handled. A frame is applied to the picture under a lock the main
 * thread also takes while the graphics chip copies the picture to the screen.
 */
#include <pspkernel.h>
#include <string.h>
#include "../common/pctl_frame.h"
#include "link.h"
#include "audio.h"

uint16_t __attribute__((aligned(64))) g_picture[PIC_STRIDE * PIC_H];
static uint8_t __attribute__((aligned(64))) g_rx[2][RX_BUFFER];
static uint8_t __attribute__((aligned(64))) g_tx[256];

static SceUID g_pic_lock = -1;
static SceUID g_pic_event = -1;

/* The latency test: the frame that showed the press, and when the press was. */
static volatile uint32_t g_lat_frame, g_lat_press;
static volatile int g_lat_armed;
static int g_bright;
static uint32_t g_lat_sum[8];
static int g_lat_n;

void link_init(void)
{
    g_pic_lock = sceKernelCreateSema("PSPControllerPicture", 0, 1, 1, NULL);
    g_pic_event = sceKernelCreateEventFlag("PSPControllerFrame", 0, 0, NULL);
}

void link_lock_picture(void)
{
    sceKernelWaitSema(g_pic_lock, 1, NULL);
}

void link_unlock_picture(void)
{
    sceKernelSignalSema(g_pic_lock, 1);
}

int link_wait_picture(uint32_t timeout_us)
{
    SceUInt to = timeout_us;
    u32 bits = 0;

    return sceKernelWaitEventFlag(g_pic_event, 1, PSP_EVENT_WAITOR | PSP_EVENT_WAITCLEAR, &bits, &to) >= 0;
}

static void send(uint8_t type, const void *payload, uint32_t length)
{
    pctl_hdr h = { PCTL_MAGIC, type, 0, length };

    if (!g_app.kmod_loaded || PCTL_HDR_SIZE + length > sizeof(g_tx))
        return;
    memcpy(g_tx, &h, PCTL_HDR_SIZE);
    memcpy(g_tx + PCTL_HDR_SIZE, payload, length);
    pctlSend(g_tx, (int)(PCTL_HDR_SIZE + length));
}

void link_lost(void)
{
    g_app.pc_connected = 0;
    g_app.have_picture = 0;
}

static void hello(const uint8_t *p, uint32_t length)
{
    pctl_hello h;
    pctl_hello_reply r;

    if (length < PCTL_HELLO_SIZE)
        return;
    memcpy(&h, p, PCTL_HELLO_SIZE);
    if (h.magic != PCTL_HELLO_MAGIC)
        return;
    g_app.session = h.session;
    g_app.have_picture = 0;
    g_app.need_key = 1;
    g_app.frames_received = 0;
    g_app.frames_shown = 0;
    g_app.bytes_received = 0;
    g_app.latency_ms = 0;
    g_app.latency_samples = 0;
    g_lat_n = 0;
    g_lat_armed = 0;
    memset(&g_app.state, 0, sizeof(g_app.state));
    audio_clear();

    memset(&r, 0, sizeof(r));
    r.magic = PCTL_HELLO_MAGIC;
    r.version = PCTL_PROTO_VERSION;
    r.usb_speed = (uint8_t)g_app.usb.speed;
    r.model = (uint8_t)g_app.usb.model;
    r.session = h.session;
    r.app_version = APP_VERSION;
    r.max_message = RX_BUFFER;
    r.width = PIC_W;
    r.height = PIC_H;
    r.pixel_format = PCTL_PIXEL_PSP5650;
    r.audio = (uint8_t)g_app.audio_ok;
    r.takeover = (uint8_t)g_app.usb.takeover;
    send(PCTL_MSG_HELLO_REPLY, &r, sizeof(r));
    g_app.pc_connected = 1;
}

/* Brightness (0..765) of the middle of the picture: the latency test's target turns it white. */
static int middle_brightness(void)
{
    int x, y, sum = 0;

    for (y = 128; y < 144; y += 4)
        for (x = 232; x < 248; x += 4) {
            uint16_t p = g_picture[y * PIC_STRIDE + x];
            sum += ((p >> 11) << 3) + (((p >> 5) & 63) << 2) + ((p & 31) << 3);
        }
    return sum / 16;
}

static void frame(const uint8_t *p, uint32_t length)
{
    pctl_frame_info info;
    uint32_t t0 = now_us();
    int r, bright;

    link_lock_picture();
    r = pctl_frame_apply(g_picture, PIC_STRIDE, p, length, &info);
    bright = middle_brightness();
    link_unlock_picture();
    g_app.decode_us = (g_app.decode_us * 7 + (now_us() - t0)) / 8;
    if (r != PCTL_FRAME_OK) {
        g_app.need_key = 1;
        g_app.rx_errors++;
        return;
    }
    if (info.flags & PCTL_FRAMEF_KEY) {
        g_app.need_key = 0;
        g_app.have_picture = 1;
    }
    g_app.frame_received = info.frame;
    g_app.frames_received++;

    /* The latency test: a press of CROSS turns the target white; the first frame that shows
       it white is the one to time. */
    if (g_app.state.flags & PCTL_STATEF_LATENCY) {
        int now_bright = bright > 500;
        if (now_bright && !g_bright && g_app.press_waiting) {
            g_lat_press = g_app.press_us;
            g_lat_frame = info.frame;
            g_lat_armed = 1;
            g_app.press_waiting = 0;
        }
        g_bright = now_bright;
    }
    sceKernelSetEventFlag(g_pic_event, 1);
}

void link_shown(uint32_t frame_no, uint32_t when)
{
    g_app.frame_drawn = frame_no;
    if (g_lat_armed && frame_no >= g_lat_frame) {
        uint32_t ms = (when - g_lat_press) / 1000, sum = 0;
        int i, n;

        g_lat_armed = 0;
        if (ms < 2000) {
            g_lat_sum[g_lat_n % 8] = ms;
            g_lat_n++;
            n = g_lat_n < 8 ? g_lat_n : 8;
            for (i = 0; i < n; i++)
                sum += g_lat_sum[i];
            g_app.latency_ms = sum / (uint32_t)n;
            g_app.latency_samples = (uint32_t)g_lat_n;
        }
    }
}

static void handle(const uint8_t *buf, int n)
{
    pctl_hdr h;
    const uint8_t *p = buf + PCTL_HDR_SIZE;

    if (n < PCTL_HDR_SIZE)
        return;
    memcpy(&h, buf, PCTL_HDR_SIZE);
    if (h.magic != PCTL_MAGIC || h.length > (uint32_t)n - PCTL_HDR_SIZE) {
        g_app.rx_errors++;
        return;
    }
    g_app.bytes_received += (uint32_t)n;
    g_app.pc_heard_us = now_us();
    if (h.type == PCTL_MSG_HELLO) {
        hello(p, h.length);
        return;
    }
    if (!g_app.pc_connected)
        return;                 /* from before this session                                    */
    switch (h.type) {
    case PCTL_MSG_STATE:
        if (h.length >= PCTL_STATE_SIZE) {
            pctl_state s;
            memcpy(&s, p, PCTL_STATE_SIZE);
            s.profile[sizeof(s.profile) - 1] = '\0';
            s.target[sizeof(s.target) - 1] = '\0';
            s.note[sizeof(s.note) - 1] = '\0';
            if (s.state != PCTL_STATE_PICTURE)
                g_app.have_picture = 0;
            g_app.state = s;
            g_app.state_seq++;
        }
        break;
    case PCTL_MSG_FRAME:
        frame(p, h.length);
        break;
    case PCTL_MSG_AUDIO:
        if (h.length >= PCTL_AUDIO_HDR_SIZE) {
            pctl_audio_hdr a;
            memcpy(&a, p, PCTL_AUDIO_HDR_SIZE);
            if (a.channels == 2 && a.format == 1 && a.rate == 44100 &&
                PCTL_AUDIO_HDR_SIZE + (uint32_t)a.frames * 4 <= h.length &&
                ((uintptr_t)(p + PCTL_AUDIO_HDR_SIZE) & 3) == 0)
                ring_write(&g_app.ring, (const uint32_t *)(p + PCTL_AUDIO_HDR_SIZE), a.frames);
        }
        break;
    case PCTL_MSG_PING:
        if (h.length >= PCTL_PING_SIZE) {
            pctl_ping ping;
            memcpy(&ping, p, PCTL_PING_SIZE);
            ping.psp_time_us = now_us();
            send(PCTL_MSG_PONG, &ping, sizeof(ping));
        }
        break;
    case PCTL_MSG_BYE:
        link_lost();
        break;
    default:
        break;
    }
}

int link_rx_thread(SceSize args, void *argp)
{
    int queued[2] = { 0, 0 }, order[2], count = 0, head = 0, errors = 0, i;

    (void)args; (void)argp;
    while (!g_app.quit) {
        int r, which;

        for (i = 0; i < 2; i++)
            if (!queued[i] && pctlRecvSubmit(g_rx[i], RX_BUFFER) == 0) {
                queued[i] = 1;
                order[(head + count) % 2] = i;
                count++;
            }
        if (count == 0) {
            sceKernelDelayThread(100 * 1000);
            continue;
        }
        r = pctlRecvWait(100 * 1000);
        if (g_app.pc_connected && now_us() - g_app.pc_heard_us > PC_SILENT_US)
            link_lost();
        if (r == 0)
            continue;
        which = order[head];
        head = (head + 1) % 2;
        count--;
        queued[which] = 0;
        if (r < 0) {
            /* A cable pulled, or the app quitting: try again calmly. */
            if (++errors > 3)
                sceKernelDelayThread(50 * 1000);
            continue;
        }
        errors = 0;
        handle(g_rx[which], r);
    }
    return 0;
}

void link_send_stats(void)
{
    pctl_stats s;

    if (!g_app.pc_connected)
        return;
    memset(&s, 0, sizeof(s));
    s.psp_time_us = now_us();
    s.frames_received = g_app.frames_received;
    s.frames_shown = g_app.frames_shown;
    s.bytes_received = g_app.bytes_received;
    s.fps_x10 = (uint16_t)g_app.fps_x10;
    s.decode_us = (uint16_t)(g_app.decode_us > 65535 ? 65535 : g_app.decode_us);
    s.draw_us = (uint16_t)(g_app.draw_us > 65535 ? 65535 : g_app.draw_us);
    s.audio_ms = (uint16_t)(ring_level(&g_app.ring) * 1000 / 44100);
    s.audio_underruns = g_app.ring.underruns;
    s.audio_dropped = g_app.ring.dropped + g_app.ring.overflowed;
    s.latency_ms = (uint16_t)g_app.latency_ms;
    s.latency_samples = (uint16_t)g_app.latency_samples;
    s.battery = (uint8_t)(g_app.battery < 0 ? 255 : g_app.battery);
    s.flags = (uint8_t)((g_app.backlight_off ? PCTL_STATSF_BACKLIGHT_OFF : 0) |
                        (g_app.charging ? PCTL_STATSF_CHARGING : 0) |
                        (g_app.menu_open ? PCTL_STATSF_MENU : 0));
    s.rx_chunk = (uint16_t)(g_app.usb.rx_chunk / 64);
    s.rx_errors = g_app.rx_errors + g_app.usb.rx_errors;
    send(PCTL_MSG_STATS, &s, sizeof(s));
}
