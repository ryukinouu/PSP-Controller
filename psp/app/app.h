/*
 * The PSP app's state, shared by its threads (main.c starts them):
 *   input  (input.c)   reads the buttons 180 times a second and sends them
 *   link   (link.c)    receives from the PC: pictures, sound, what the PC is doing
 *   audio  (audio.c)   plays the sound
 *   main               draws: the PC's picture, or a screen saying what is going on
 *
 * Free of PSP headers, so the screens can be drawn by the tests on the PC too.
 */
#ifndef PCTL_APP_H
#define PCTL_APP_H

#include <stdint.h>
#include "../common/pctl_proto.h"
#include "../kmod/pctlusb.h"
#include "draw.h"
#include "filter.h"
#include "ring.h"

#define APP_VERSION         0x000101        /* 0.1.1                                           */
#define APP_VERSION_TEXT    "0.1.1"

#define PIC_STRIDE          512
#define PIC_W               480
#define PIC_H               272
#define RX_BUFFER           ((PCTL_MAX_MESSAGE + 63) & ~63)
#define PC_SILENT_US        3000000         /* no word from the PC this long: it is gone       */
#define AUDIO_RING_FRAMES   16384
#define AUDIO_BLOCK         512             /* frames per output call: 11.6 ms                 */

typedef enum {
    MENU_BACK,
    MENU_SCREEN,
    MENU_RATE,
    MENU_QUIT,
    MENU_COUNT
} MenuItem;

typedef struct {
    /* The USB part (pctlusb.prx). */
    int kmod_loaded;
    int kmod_error;                 /* why it did not load or start, 0 if it did               */
    PctlUsbStatus usb;
    uint32_t attach_seen_us;        /* when the cable was first seen without the PC's driver   */

    /* The PC. */
    volatile int pc_connected;      /* a HELLO came on this connection, and the PC is not silent */
    volatile uint32_t pc_heard_us;
    volatile uint32_t session;
    pctl_state state;               /* the PC's last STATE                                     */
    volatile uint32_t state_seq;

    /* The picture. */
    volatile int have_picture;      /* a key frame arrived in this session                     */
    volatile int need_key;          /* the picture is incomplete: ask for a key frame          */
    volatile uint32_t frame_received;   /* the newest frame applied                            */
    volatile uint32_t frame_drawn;      /* the newest frame put on the screen                  */
    volatile uint32_t frame_shown;      /* the newest frame the screen has started showing     */
    uint32_t frames_received, frames_shown, bytes_received, rx_errors;
    uint32_t decode_us, draw_us;    /* averages                                                */
    uint32_t fps_x10;

    /* Input and the latency test. */
    volatile uint32_t input_seq;
    volatile uint32_t buttons_raw;  /* for the screens                                         */
    volatile uint32_t press_us;     /* when CROSS last went down (latency test)                */
    volatile int press_waiting;
    uint32_t latency_ms, latency_samples;

    /* Sound. */
    AudioRing ring;
    int audio_ok;

    /* The menu and the screen. */
    volatile int menu_open;
    int menu_sel;
    volatile int backlight_off;
    int show_rate;
    int battery;                    /* percent, -1 unknown                                     */
    int charging;

    volatile int quit;
} App;

extern App g_app;

/* Microseconds, wrapping every 71 minutes: compare differences only. */
uint32_t now_us(void);

/* screens.c: drawing into a 480x272 canvas. */
void screens_init(void);
void screen_status(Canvas *c, const App *a, uint32_t now);
void screen_menu(Canvas *c, const App *a);
void screen_rate(Canvas *c, const App *a);
/* The name of the screen screen_status() draws now, for the tests' records. */
const char *screen_name(const App *a, uint32_t now);

#endif
