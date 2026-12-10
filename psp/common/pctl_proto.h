/*
 * PSP-Controller link protocol, version 1: what the PSP app and the PC app say to each other
 * over the USB cable. docs/protocol.md explains it; src-tauri/src/proto.rs is the PC's side.
 *
 * Every message is one USB transfer: an 8-byte header and its payload, little endian. A
 * transfer whose length is a multiple of 64 bytes gets one zero byte added at its end, so that
 * it always ends with a short packet and the receiver's request completes at once (the header
 * says how long the message really is).
 *
 * Plain C99, shared by the PSP app, the PSP's kernel module and (compiled for the PC) the PC
 * app's tests and its pretend PSP.
 */
#ifndef PCTL_PROTO_H
#define PCTL_PROTO_H

#include <stdint.h>

/* ---- the USB device ----------------------------------------------------------------------- */

#define PCTL_USB_VID            0x054C  /* filled in by the PSP's bus driver                   */
#define PCTL_USB_PID            0xC0C1  /* PSP-Controller's own product ID                     */
#define PCTL_USB_BCD            0x0100
#define PCTL_WCID_VENDOR_CODE   0x43    /* Microsoft OS descriptors: Windows binds WinUSB      */
#define PCTL_EP_IN              0x81    /* bulk, PSP -> PC                                     */
#define PCTL_EP_OUT             0x02    /* bulk, PC -> PSP                                     */

/* Product IDs of the other Raven Suite apps' USB functions on the PSP. */
#define PCTL_PID_PROJECTOR      0x01C9  /* PSP-Projector's plugin ("PSP Type B")              */
#define PCTL_PID_CONNECT_PLAIN  0xC0DE  /* PSP-Connect's usblink.prx                           */
#define PCTL_PID_CONNECT_WCID   0xC0DF
#define PCTL_PID_CONNECT_SHARED 0xC0E0  /* PSP-Connect next to PSP-Projector                   */

/* ---- messages ----------------------------------------------------------------------------- */

#define PCTL_PROTO_VERSION      1
#define PCTL_MAGIC              0x4350  /* "PC" */
#define PCTL_HELLO_MAGIC        0x4C544350u /* "PCTL" */
#define PCTL_HDR_SIZE           8

/* Biggest message either side sends: a frame with every tile sent raw, and room to spare. */
#define PCTL_MAX_MESSAGE        (288 * 1024)

/* PC -> PSP */
#define PCTL_MSG_HELLO          0x01
#define PCTL_MSG_STATE          0x02
#define PCTL_MSG_FRAME          0x03
#define PCTL_MSG_AUDIO          0x04
#define PCTL_MSG_PING           0x05
#define PCTL_MSG_BYE            0x06
/* PSP -> PC */
#define PCTL_MSG_HELLO_REPLY    0x41
#define PCTL_MSG_INPUT          0x42
#define PCTL_MSG_STATS          0x43
#define PCTL_MSG_PONG           0x44

typedef struct {
    uint16_t magic;             /* PCTL_MAGIC                                                  */
    uint8_t type;               /* PCTL_MSG_*                                                  */
    uint8_t flags;              /* 0                                                           */
    uint32_t length;            /* payload bytes after this header                             */
} pctl_hdr;

/* HELLO: a PC app starts a session. The PSP answers with HELLO_REPLY and then its input. */
typedef struct {
    uint32_t magic;             /* PCTL_HELLO_MAGIC                                            */
    uint16_t version;           /* PCTL_PROTO_VERSION                                          */
    uint16_t flags;
    uint32_t session;           /* chosen by the PC, echoed in HELLO_REPLY                     */
    uint32_t reserved;
} pctl_hello;

#define PCTL_SPEED_FULL         1
#define PCTL_SPEED_HIGH         2

#define PCTL_TAKEOVER_PROJECTOR 0x01 /* PSP-Projector's USB function was stopped for us       */
#define PCTL_TAKEOVER_CONNECT   0x02 /* PSP-Connect's                                         */

typedef struct {
    uint32_t magic;             /* PCTL_HELLO_MAGIC                                            */
    uint16_t version;           /* PCTL_PROTO_VERSION                                          */
    uint8_t usb_speed;          /* PCTL_SPEED_*                                                */
    uint8_t model;              /* sceKernelGetModel(): 0 = PSP-1000, 1 = 2000, 2 = 3000, ...  */
    uint32_t session;           /* the HELLO's                                                 */
    uint32_t app_version;       /* 0x00MMmmpp: 0x000100 = 0.1.0                                */
    uint32_t max_message;       /* the biggest message the PSP takes                           */
    uint16_t width, height;     /* the picture: 480 x 272                                      */
    uint8_t pixel_format;       /* PCTL_PIXEL_PSP5650                                          */
    uint8_t audio;              /* 1: the PSP plays AUDIO                                      */
    uint8_t takeover;           /* PCTL_TAKEOVER_*                                             */
    uint8_t reserved;
} pctl_hello_reply;

/* STATE: what the PC is doing, shown on the PSP while no picture comes. Sent after HELLO_REPLY
   and on every change. (PING, once a second, tells the PSP that the PC is still there.) */
#define PCTL_STATE_STOPPED      0   /* the PC app is open but stopped                          */
#define PCTL_STATE_CONTROLS     1   /* running: controls only, no picture                      */
#define PCTL_STATE_PICTURE      2   /* running: frames follow                                  */
#define PCTL_STATE_NO_WINDOW    3   /* running, but the game's window is not chosen or gone    */
#define PCTL_STATE_REFUSED      4   /* another app holds the PSP on the PC                     */

#define PCTL_STATEF_SOUND       0x01 /* AUDIO follows                                          */
#define PCTL_STATEF_IN_FRONT    0x02 /* the game's window has the keyboard: input goes to it   */
#define PCTL_STATEF_LATENCY     0x04 /* latency test running: watch the picture's centre       */

typedef struct {
    uint8_t state;              /* PCTL_STATE_*                                                */
    uint8_t flags;              /* PCTL_STATEF_*                                               */
    uint16_t reserved;
    char profile[40];           /* the profile's name, UTF-8, zero-terminated                  */
    char target[40];            /* the game's window, UTF-8, zero-terminated                   */
    char note[80];              /* a line for the PSP's screen, UTF-8                          */
} pctl_state;

/* FRAME: changes to the 480x272 picture, in 16x16 tiles (30 x 17 of them), applied in order to
   the picture the PSP already has. A key frame sends every tile. Pixels are in the PSP's own
   16-bit layout (GU_PSM_5650): red in bits 0-4, green in 5-10, blue in 11-15, so the PSP copies
   them to its screen as they are. */
#define PCTL_PIXEL_PSP5650      1
#define PCTL_TILE               16
#define PCTL_TILES_X            30
#define PCTL_TILES_Y            17
#define PCTL_TILES              (PCTL_TILES_X * PCTL_TILES_Y)
#define PCTL_FRAMEF_KEY         0x01

typedef struct {
    uint32_t frame;             /* counts up from 1 in a session                               */
    uint32_t input_seq;         /* the newest INPUT the PC had handled when it took the picture */
    uint32_t pc_time_ms;        /* when the PC took the picture (its own clock)                */
    uint16_t width, height;     /* 480, 272                                                    */
    uint16_t tiles;             /* tile records that follow                                    */
    uint8_t pixel_format;       /* PCTL_PIXEL_PSP5650                                          */
    uint8_t flags;              /* PCTL_FRAMEF_*                                               */
    uint32_t reserved;
} pctl_frame_hdr;

/* Tile records, each starting at an even offset:
     u16 index (ty * 30 + tx), u8 kind, u8 extra, then
     FILL: u16 colour, u16 0                              (8 bytes in all)
     RAW:  256 pixels, row by row                         (516 bytes)
     RLE:  u16 n, n bytes of runs, one 0 if n is odd      (6 + n, rounded up to even)
     PAL4: extra = colours (1..16); the colours, then 128 bytes of 4-bit indices, the
           first pixel of each pair in the low half       (4 + 2 * colours + 128)
     PAL8: extra = colours - 1 (1..256); the colours, then 256 bytes of indices
                                                          (4 + 2 * colours + 256)
   extra is 0 for the others. A run starts with a byte c: c < 0x80 is c + 1 pixels that
   follow; c >= 0x80 is c - 0x7F copies of the one pixel that follows. Pixels are the PSP's
   5650 (above), little endian, row by row within the tile. */
#define PCTL_TILE_FILL          0
#define PCTL_TILE_RAW           1
#define PCTL_TILE_RLE           2
#define PCTL_TILE_PAL4          3
#define PCTL_TILE_PAL8          4

/* AUDIO: the game's sound, 16-bit stereo PCM. */
typedef struct {
    uint32_t seq;
    uint32_t rate;              /* 44100                                                        */
    uint16_t frames;            /* sample frames that follow (4 bytes each)                     */
    uint8_t channels;           /* 2                                                            */
    uint8_t format;             /* 1: signed 16-bit little endian                               */
} pctl_audio_hdr;

typedef struct {
    uint32_t id;
    uint32_t pc_time_ms;
    uint32_t psp_time_us;       /* PONG only                                                   */
} pctl_ping;

#define PCTL_BYE_CLOSED         0   /* the PC app was closed                                   */
#define PCTL_BYE_REFUSED        1   /* PSP-Projector or PSP-Connect started on the PC          */

typedef struct {
    uint32_t reason;
} pctl_bye;

/* INPUT: the controls, sent at once on every change and every 50 ms. Buttons use pspctrl.h's
   bits. `downs` holds every button that went down since the INPUT before, so a press shorter
   than one message still arrives. */
#define PCTL_BTN_SELECT         0x000001
#define PCTL_BTN_START          0x000008
#define PCTL_BTN_UP             0x000010
#define PCTL_BTN_RIGHT          0x000020
#define PCTL_BTN_DOWN           0x000040
#define PCTL_BTN_LEFT           0x000080
#define PCTL_BTN_L              0x000100
#define PCTL_BTN_R              0x000200
#define PCTL_BTN_TRIANGLE       0x001000
#define PCTL_BTN_CIRCLE         0x002000
#define PCTL_BTN_CROSS          0x004000
#define PCTL_BTN_SQUARE         0x008000
#define PCTL_BTN_ALL            0x00F3F9

#define PCTL_INPUTF_HEARTBEAT   0x01 /* nothing changed                                        */
#define PCTL_INPUTF_MENU        0x02 /* PSP-Controller's menu is open on the PSP: all released  */
#define PCTL_INPUTF_KEYFRAME    0x04 /* the PSP's picture is incomplete: send every tile       */

typedef struct {
    uint32_t seq;               /* counts up by one per INPUT                                  */
    uint32_t psp_time_us;
    uint32_t buttons;           /* held now                                                    */
    uint32_t downs;             /* went down since the INPUT before                            */
    uint8_t lx, ly;             /* the stick, 0..255, 128 in the middle                        */
    uint8_t flags;              /* PCTL_INPUTF_*                                               */
    uint8_t reserved;
    uint32_t frame_shown;       /* the newest FRAME on the PSP's screen                        */
} pctl_input;

/* STATS: once a second, what the PSP saw. */
#define PCTL_STATSF_BACKLIGHT_OFF 0x01
#define PCTL_STATSF_CHARGING    0x02
#define PCTL_STATSF_MENU        0x04

typedef struct {
    uint32_t psp_time_us;
    uint32_t frames_received;   /* since the session started                                  */
    uint32_t frames_shown;
    uint32_t bytes_received;
    uint16_t fps_x10;           /* pictures shown per second, times ten                        */
    uint16_t decode_us;         /* average time to apply a frame                               */
    uint16_t draw_us;           /* average time to put it on the screen                        */
    uint16_t audio_ms;          /* sound waiting to be played                                  */
    uint32_t audio_underruns;
    uint32_t audio_dropped;     /* sample frames dropped to catch up                           */
    uint16_t latency_ms;        /* button to picture, from the latency test (0: none yet)      */
    uint16_t latency_samples;
    uint8_t battery;            /* percent, 255: unknown                                       */
    uint8_t flags;              /* PCTL_STATSF_*                                               */
    uint16_t rx_chunk;          /* bytes per USB receive request, / 64                         */
    uint32_t rx_errors;
} pctl_stats;

/* ---- sizes, checked where the compiler allows ------------------------------------------- */

#define PCTL_HELLO_SIZE         16
#define PCTL_HELLO_REPLY_SIZE   28
#define PCTL_STATE_SIZE         164
#define PCTL_FRAME_HDR_SIZE     24
#define PCTL_AUDIO_HDR_SIZE     12
#define PCTL_PING_SIZE          12
#define PCTL_BYE_SIZE           4
#define PCTL_INPUT_SIZE         24
#define PCTL_STATS_SIZE         44

#if defined(__STDC_VERSION__) && __STDC_VERSION__ >= 201112L
_Static_assert(sizeof(pctl_hdr) == PCTL_HDR_SIZE, "pctl_hdr");
_Static_assert(sizeof(pctl_hello) == PCTL_HELLO_SIZE, "pctl_hello");
_Static_assert(sizeof(pctl_hello_reply) == PCTL_HELLO_REPLY_SIZE, "pctl_hello_reply");
_Static_assert(sizeof(pctl_state) == PCTL_STATE_SIZE, "pctl_state");
_Static_assert(sizeof(pctl_frame_hdr) == PCTL_FRAME_HDR_SIZE, "pctl_frame_hdr");
_Static_assert(sizeof(pctl_audio_hdr) == PCTL_AUDIO_HDR_SIZE, "pctl_audio_hdr");
_Static_assert(sizeof(pctl_ping) == PCTL_PING_SIZE, "pctl_ping");
_Static_assert(sizeof(pctl_input) == PCTL_INPUT_SIZE, "pctl_input");
_Static_assert(sizeof(pctl_stats) == PCTL_STATS_SIZE, "pctl_stats");
#endif

/* The length a message of `n` bytes is sent with: never a multiple of 64. */
static inline uint32_t pctl_wire_length(uint32_t n)
{
    return (n % 64u) == 0 ? n + 1 : n;
}

#endif
