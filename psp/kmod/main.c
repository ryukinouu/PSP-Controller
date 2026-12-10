/*
 * pctlusb.prx: PSP-Controller's USB link on the PSP (see pctlusb.h).
 *
 * Three kernel threads:
 *   start  brings USB up once (waiting for another app's plugin to finish first, see below)
 *   tx     sends to the PC: the newest controls first, then the other messages in order
 *   rx     fills the buffers the app hands over, one message from the PC in each
 *
 * Sharing the PSP's USB port. Only one USB function should be up while PSP-Controller runs, so
 * that the PC sees one plain device. Two other apps of the suite have kernel plugins that may
 * have been loaded with this app by the custom firmware (when they are enabled for homebrew):
 *   - PSP-Projector's plugin starts the bus and its own function (product 01C9) as soon as it is
 *     loaded, never stops it and never tries again once it is up. Started after us it only
 *     finds the bus taken and keeps asking every few seconds, which is harmless.
 *   - PSP-Connect's usblink.prx brings its function up from a thread of its own ("usblink_auto"),
 *     after waiting for PSP-Projector's for up to 20 seconds, and joins a function that is up
 *     already. Once that thread is done it starts nothing by itself.
 * So the start thread waits until those plugins have done their starting, then takes their
 * function down (deactivate, then stop the driver) and brings ours up. Their plugins see a
 * disconnect and wait. When the app ends, the PSP leaves the game and both are unloaded; if
 * pctlStop() is called first, their functions are brought back.
 */
#include <pspkernel.h>
#include <pspsdk.h>
#include <pspusb.h>
#include <pspusbbus.h>
#include <pspctrl.h>
#include <pspdisplay_kernel.h>
#include <pspsysmem_kernel.h>
#include <psploadcore.h>
#include <pspthreadman_kernel.h>
#include <string.h>

#include "internal.h"

PSP_MODULE_INFO(PCTLUSB_MODULE_NAME, PSP_MODULE_KERNEL, 1, 0);

#define ERR_BUSY            ((int)0x80010010)   /* two buffers are handed over already        */
#define ERR_ARG             ((int)0x80010016)
#define ERR_TOO_LONG        ((int)0x80010022)   /* a message longer than the buffer           */
#define ERR_CANCELLED       ((int)0x80010003)
#define ERR_NOT_RUNNING     ((int)0x80010013)

#define RX_CHUNK_FIRST      (32 * 1024)         /* bytes per receive request                  */
#define RX_CHUNK_SAFE       (8 * 1024)          /* used if the bigger one is refused          */
#define WAIT_SLICE_US       200000
#define PROJECTOR_WAIT_MS   4000
#define CONNECT_WAIT_MS     25000
#define REENUMERATE_US      300000
#define TXQ_SLOTS           6
#define TXQ_SIZE            256

SceUID g_ev_rx = -1, g_ev_tx = -1, g_ev_user = -1;
PctlUsbStatus g_st;

static int g_registered;
static volatile int g_stop;
static SceUID g_start_thid = -1, g_rx_thid = -1, g_tx_thid = -1;

/* What was started, to be undone in this order. */
static int g_bus_started, g_drv_started, g_activated;
static u32 g_restore_pid;

/* Sending. */
static pctl_input g_input;
static volatile int g_input_pending;
static u8 g_txq[TXQ_SLOTS][TXQ_SIZE];
static int g_txq_len[TXQ_SLOTS];
static int g_txq_head, g_txq_count;
static u8 g_txbuf[TXQ_SIZE + 64] __attribute__((aligned(64)));

/* Receiving: the buffers the app handed over, oldest first. */
#define SLOT_FREE   0
#define SLOT_QUEUED 1
#define SLOT_ACTIVE 2
#define SLOT_DONE   3
typedef struct {
    u8 *buf;
    int size;
    volatile int state;
    volatile int result;
} RxSlot;
static RxSlot g_rx[2];
static int g_rx_head, g_rx_count;
static volatile int g_rx_cancel;
static u8 g_discard[RX_CHUNK_SAFE] __attribute__((aligned(64)));

static int g_saved_brightness = -1;

/* ---- small helpers ----------------------------------------------------------------------- */

static void note_error(const char *where, int code)
{
    if (g_st.error != 0)
        return;
    g_st.error = code;
    strncpy(g_st.error_where, where, sizeof(g_st.error_where) - 1);
    g_st.error_where[sizeof(g_st.error_where) - 1] = '\0';
}

/* A caller in user mode may only pass its own memory. */
static int user_range_ok(u32 k1, const void *p, u32 size)
{
    u32 a = (u32)p;
    return (((a | (a + size) | size) & k1) >> 31) == 0;
}

static void raise_both(u32 bits)
{
    sceKernelSetEventFlag(g_ev_rx, bits);
    sceKernelSetEventFlag(g_ev_tx, bits);
}

/* Waits for `bits` on `ev` (cleared when seen). 1 if any came, 0 on timeout or stop. */
static int wait_bits(SceUID ev, u32 bits, u32 timeout_us)
{
    u32 got = 0;
    SceUInt to = timeout_us;

    if (sceKernelWaitEventFlag(ev, bits | EV_STOP, PSP_EVENT_WAITOR, &got, &to) < 0)
        return 0;
    sceKernelClearEventFlag(ev, ~(got & bits));
    return (got & bits) != 0 && !g_stop;
}

/* ---- the other apps' plugins ------------------------------------------------------------- */

/* 1 while PSP-Connect's usblink.prx is still bringing its USB function up. */
static int connect_starting(void)
{
    SceUID ids[256];
    int count = 0, i;

    if (sceKernelGetThreadmanIdList(SCE_KERNEL_TMID_Thread, ids, 256, &count) < 0)
        return 0;
    if (count > 256)
        count = 256;
    for (i = 0; i < count; i++) {
        SceKernelThreadInfo info;

        memset(&info, 0, sizeof(info));
        info.size = sizeof(info);
        if (sceKernelReferThreadStatus(ids[i], &info) < 0)
            continue;
        if (strcmp(info.name, PCTLUSB_CONNECT_STARTER) == 0)
            return (info.status & (PSP_THREAD_STOPPED | PSP_THREAD_KILLED)) == 0;
    }
    return 0;
}

/* Waits up to `ms` while `busy()` says so. */
static void wait_while(int (*busy)(void), int ms)
{
    int waited;

    for (waited = 0; waited < ms && !g_stop && busy(); waited += 100)
        sceKernelDelayThread(100 * 1000);
}

static int projector_starting(void)
{
    return (sceUsbGetState() & PSP_USB_ACTIVATED) == 0;
}

/* Takes down the USB function that is up and stops the drivers of the suite's other apps. */
static void take_over(void)
{
    /* The product ID the function is up under, most likely first. */
    static const u32 projector_first[] = {
        PCTL_PID_PROJECTOR, PCTL_PID_CONNECT_SHARED, PCTL_PID_CONNECT_WCID, PCTL_PID_CONNECT_PLAIN
    };
    static const u32 connect_first[] = {
        PCTL_PID_CONNECT_SHARED, PCTL_PID_CONNECT_WCID, PCTL_PID_CONNECT_PLAIN, PCTL_PID_PROJECTOR
    };
    const u32 *pids = (g_st.found & PCTLUSB_FOUND_CONNECT) ? connect_first : projector_first;
    int i;

    for (i = 0; i < 4 && (sceUsbGetState() & PSP_USB_ACTIVATED); i++) {
        if (sceUsbDeactivate(pids[i]) >= 0 && !(sceUsbGetState() & PSP_USB_ACTIVATED))
            g_restore_pid = pids[i];
    }
    if (sceUsbStop(PCTLUSB_PROJECTOR_DRIVER, 0, 0) >= 0)
        g_st.takeover |= PCTL_TAKEOVER_PROJECTOR;
    if (sceUsbStop(PCTLUSB_CONNECT_DRIVER, 0, 0) >= 0)
        g_st.takeover |= PCTL_TAKEOVER_CONNECT;
    /* Long enough for the PC to see that device leave before ours comes. */
    sceKernelDelayThread(REENUMERATE_US);
}

/* Brings their functions back (pctlStop). */
static void give_back(void)
{
    if (g_st.takeover & PCTL_TAKEOVER_PROJECTOR)
        sceUsbStart(PCTLUSB_PROJECTOR_DRIVER, 0, 0);
    if (g_st.takeover & PCTL_TAKEOVER_CONNECT)
        sceUsbStart(PCTLUSB_CONNECT_DRIVER, 0, 0);
    if (g_st.takeover && g_restore_pid) {
        sceKernelDelayThread(REENUMERATE_US);
        sceUsbActivate(g_restore_pid);
    }
    g_st.takeover = 0;
    g_restore_pid = 0;
}

/* ---- bringing USB up and down ------------------------------------------------------------ */

static int usb_up(void)
{
    int r;

    g_st.found = 0;
    if (sceKernelFindModuleByName(PCTLUSB_PROJECTOR_MODULE) != NULL)
        g_st.found |= PCTLUSB_FOUND_PROJECTOR;
    if (sceKernelFindModuleByName(PCTLUSB_CONNECT_MODULE) != NULL)
        g_st.found |= PCTLUSB_FOUND_CONNECT;

    if (g_st.found & PCTLUSB_FOUND_PROJECTOR) {
        g_st.phase = PCTLUSB_PHASE_WAIT_PROJECTOR;
        wait_while(projector_starting, PROJECTOR_WAIT_MS);
    }
    if (g_st.found & PCTLUSB_FOUND_CONNECT) {
        g_st.phase = PCTLUSB_PHASE_WAIT_CONNECT;
        wait_while(connect_starting, CONNECT_WAIT_MS);
    }
    if (g_stop)
        return ERR_CANCELLED;

    g_st.phase = PCTLUSB_PHASE_STARTING;
    if (sceUsbGetState() & PSP_USB_ACTIVATED)
        take_over();

    /* A bus started by someone else (PSP-Projector, or USB charging) is fine. */
    r = sceUsbStart(PSP_USBBUS_DRIVERNAME, 0, 0);
    g_bus_started = (r >= 0);

    r = sceUsbStart(PCTLUSB_DRIVER_NAME, 0, 0);
    if (r < 0) {
        note_error("sceUsbStart", r);
        return r;
    }
    g_drv_started = 1;
    r = sceUsbActivate(PCTL_USB_PID);
    if (r < 0) {
        note_error("sceUsbActivate", r);
        return r;
    }
    g_activated = 1;
    return 0;
}

static void usb_down(void)
{
    if (g_activated)
        sceUsbDeactivate(PCTL_USB_PID);
    g_activated = 0;
    if (g_drv_started)
        sceUsbStop(PCTLUSB_DRIVER_NAME, 0, 0);
    g_drv_started = 0;
    if (g_st.takeover) {
        give_back();
    } else if (g_bus_started) {
        sceUsbStop(PSP_USBBUS_DRIVERNAME, 0, 0);
    }
    g_bus_started = 0;
    g_st.attached = 0;
}

/* ---- sending ----------------------------------------------------------------------------- */

/* Copies the next message to send into g_txbuf: the controls first. Returns its length. */
static int next_to_send(void)
{
    int len = 0, intr = pspSdkDisableInterrupts();

    if (g_input_pending) {
        pctl_hdr h = { PCTL_MAGIC, PCTL_MSG_INPUT, 0, PCTL_INPUT_SIZE };

        memcpy(g_txbuf, &h, PCTL_HDR_SIZE);
        memcpy(g_txbuf + PCTL_HDR_SIZE, &g_input, PCTL_INPUT_SIZE);
        g_input.downs = 0;
        g_input_pending = 0;
        len = PCTL_HDR_SIZE + PCTL_INPUT_SIZE;
    } else if (g_txq_count > 0) {
        len = g_txq_len[g_txq_head];
        memcpy(g_txbuf, g_txq[g_txq_head], len);
        g_txq_head = (g_txq_head + 1) % TXQ_SLOTS;
        g_txq_count--;
    }
    pspSdkEnableInterrupts(intr);
    return len;
}

static int tx_thread(SceSize args, void *argp)
{
    (void)args; (void)argp;

    while (!g_stop) {
        int len, wire, sent = 0;

        if (!g_st.attached) {
            wait_bits(g_ev_tx, EV_ATTACH, WAIT_SLICE_US);
            continue;
        }
        len = next_to_send();
        if (len == 0) {
            wait_bits(g_ev_tx, EV_KICK | EV_ATTACH, WAIT_SLICE_US);
            continue;
        }
        wire = (int)pctl_wire_length((u32)len);
        if (wire > len)
            g_txbuf[len] = 0;
        if (drv_send(g_txbuf, wire) < 0) {
            g_st.tx_errors++;
            sceKernelDelayThread(10 * 1000);
            continue;
        }
        /* The PC may not be reading (its app is not running): the transfer then waits here,
           while newer controls replace the ones waiting in g_input. A detach or a stop
           cancels it. */
        while (!wait_bits(g_ev_tx, EV_DONE, WAIT_SLICE_US)) {
            if (g_stop) {
                drv_cancel_tx();
                wait_bits(g_ev_tx, EV_DONE, WAIT_SLICE_US);
                return 0;
            }
            if (!g_st.attached)
                drv_cancel_tx();
        }
        if (drv_send_result(&sent) == 0)
            g_st.tx_messages++;
        else
            g_st.tx_errors++;
    }
    return 0;
}

/* ---- receiving --------------------------------------------------------------------------- */

static RxSlot *next_queued(void)
{
    int i;

    for (i = 0; i < g_rx_count; i++) {
        RxSlot *s = &g_rx[(g_rx_head + i) % 2];
        if (s->state == SLOT_QUEUED)
            return s;
    }
    return NULL;
}

static void finish(RxSlot *s, int result)
{
    s->result = result;
    s->state = SLOT_DONE;
    sceKernelSetEventFlag(g_ev_user, EV_SLOT);
}

/*
 * One receive request into `buf`. Returns the bytes received (>= 0) or the request's error.
 * Waits for the request's own completion in every case, so its structure is free afterwards.
 */
static int receive_once(u8 *buf, int size)
{
    int r, got = 0;

    r = drv_recv(buf, size);
    if (r < 0 && size > RX_CHUNK_SAFE) {
        /* The bus driver refused a request this big: use the size known to work. */
        g_st.rx_chunk = RX_CHUNK_SAFE;
        return 0x7FFFFFFF;
    }
    if (r < 0)
        return r;
    while (!wait_bits(g_ev_rx, EV_DONE, WAIT_SLICE_US)) {
        if (g_stop || g_rx_cancel || !g_st.attached)
            drv_cancel_rx();
    }
    r = drv_recv_result(&got);
    return r != 0 ? (r < 0 ? r : -r) : got;
}

/* Receives one message into slot `s`: request after request until a short packet ends it. */
static void receive_message(RxSlot *s)
{
    int off = 0;

    for (;;) {
        int want = s->size - off, got;

        if (want > (int)g_st.rx_chunk)
            want = (int)g_st.rx_chunk;
        if (want <= 0) {
            /* Longer than the buffer: read the rest away, so the next message starts clean. */
            do {
                got = receive_once(g_discard, sizeof(g_discard));
            } while (got == (int)sizeof(g_discard));
            g_st.rx_errors++;
            finish(s, got < 0 ? got : ERR_TOO_LONG);
            return;
        }
        got = receive_once(s->buf + off, want);
        if (got == 0x7FFFFFFF)
            continue;                   /* asked again with the smaller size                   */
        if (got < 0) {
            g_st.rx_errors++;
            finish(s, g_rx_cancel ? ERR_CANCELLED : got);
            return;
        }
        off += got;
        if (got < want) {
            g_st.rx_messages++;
            g_st.rx_bytes += off;
            finish(s, off > 0 ? off : ERR_ARG);
            return;
        }
    }
}

static int rx_thread(SceSize args, void *argp)
{
    (void)args; (void)argp;

    while (!g_stop) {
        RxSlot *s;

        if (g_rx_cancel) {
            int intr = pspSdkDisableInterrupts();
            int i;

            for (i = 0; i < 2; i++)
                if (g_rx[i].state == SLOT_QUEUED)
                    finish(&g_rx[i], ERR_CANCELLED);
            g_rx_cancel = 0;
            pspSdkEnableInterrupts(intr);
        }
        if (!g_st.attached) {
            wait_bits(g_ev_rx, EV_ATTACH | EV_KICK, WAIT_SLICE_US);
            continue;
        }
        s = next_queued();
        if (s == NULL) {
            wait_bits(g_ev_rx, EV_KICK | EV_DETACH, WAIT_SLICE_US);
            continue;
        }
        s->state = SLOT_ACTIVE;
        receive_message(s);
    }
    return 0;
}

/* ---- threads ----------------------------------------------------------------------------- */

static int start_thread(SceSize args, void *argp)
{
    int r;

    (void)args; (void)argp;
    r = usb_up();
    if (r < 0) {
        usb_down();
        g_st.phase = PCTLUSB_PHASE_FAILED;
        return 0;
    }
    g_rx_thid = sceKernelCreateThread("PSPControllerRx", rx_thread, 0x10, 0x2000, 0, NULL);
    g_tx_thid = sceKernelCreateThread("PSPControllerTx", tx_thread, 0x10, 0x2000, 0, NULL);
    if (g_rx_thid < 0 || g_tx_thid < 0) {
        note_error("sceKernelCreateThread", g_rx_thid < 0 ? g_rx_thid : g_tx_thid);
        usb_down();
        g_st.phase = PCTLUSB_PHASE_FAILED;
        return 0;
    }
    sceKernelStartThread(g_rx_thid, 0, NULL);
    sceKernelStartThread(g_tx_thid, 0, NULL);
    g_st.phase = PCTLUSB_PHASE_RUNNING;
    return 0;
}

static void end_thread(SceUID *thid)
{
    SceUInt to = 1000 * 1000;

    if (*thid < 0)
        return;
    if (sceKernelWaitThreadEnd(*thid, &to) < 0)
        sceKernelTerminateThread(*thid);
    sceKernelDeleteThread(*thid);
    *thid = -1;
}

/* ---- the app's calls --------------------------------------------------------------------- */

int pctlStart(void)
{
    u32 k1 = pspSdkSetK1(0);
    int r = 0;

    if (g_start_thid < 0 && g_registered) {
        g_stop = 0;
        g_st.error = 0;
        g_st.error_where[0] = '\0';
        g_st.rx_chunk = RX_CHUNK_FIRST;
        g_st.phase = PCTLUSB_PHASE_STARTING;
        sceKernelClearEventFlag(g_ev_rx, 0);
        sceKernelClearEventFlag(g_ev_tx, 0);
        g_start_thid = sceKernelCreateThread("PSPControllerStart", start_thread, 0x18, 0x4000, 0, NULL);
        if (g_start_thid < 0) {
            r = g_start_thid;
            note_error("sceKernelCreateThread", r);
            g_st.phase = PCTLUSB_PHASE_FAILED;
        } else {
            sceKernelStartThread(g_start_thid, 0, NULL);
        }
    } else if (!g_registered) {
        r = g_st.error ? g_st.error : ERR_NOT_RUNNING;
    }
    pspSdkSetK1(k1);
    return r;
}

int pctlStop(void)
{
    u32 k1 = pspSdkSetK1(0);
    int i;

    g_stop = 1;
    raise_both(EV_STOP);
    end_thread(&g_start_thid);
    drv_cancel_tx();
    drv_cancel_rx();
    end_thread(&g_tx_thid);
    end_thread(&g_rx_thid);
    for (i = 0; i < 2; i++)
        if (g_rx[i].state == SLOT_QUEUED || g_rx[i].state == SLOT_ACTIVE)
            finish(&g_rx[i], ERR_CANCELLED);
    if (g_st.phase == PCTLUSB_PHASE_RUNNING)
        usb_down();
    g_st.phase = PCTLUSB_PHASE_IDLE;
    if (g_saved_brightness > 0) {
        sceDisplaySetBrightness(g_saved_brightness, 0);
        g_saved_brightness = -1;
    }
    pspSdkSetK1(k1);
    return 0;
}

int pctlGetStatus(PctlUsbStatus *out)
{
    u32 k1 = pspSdkGetK1();
    int r = 0;

    pspSdkSetK1(0);
    if (out == NULL || !user_range_ok(k1, out, sizeof(*out))) {
        r = ERR_ARG;
    } else {
        g_st.size = sizeof(g_st);
        g_st.usb_state = (u32)sceUsbGetState();
        memcpy(out, &g_st, sizeof(g_st));
    }
    pspSdkSetK1(k1);
    return r;
}

int pctlPostInput(const pctl_input *input)
{
    u32 k1 = pspSdkGetK1();
    pctl_input in;
    int intr;

    pspSdkSetK1(0);
    if (input == NULL || !user_range_ok(k1, input, sizeof(*input))) {
        pspSdkSetK1(k1);
        return ERR_ARG;
    }
    memcpy(&in, input, sizeof(in));
    intr = pspSdkDisableInterrupts();
    if (g_input_pending)
        in.downs |= g_input.downs;      /* a press the PC has not been told about yet        */
    g_input = in;
    g_input_pending = 1;
    pspSdkEnableInterrupts(intr);
    sceKernelSetEventFlag(g_ev_tx, EV_KICK);
    pspSdkSetK1(k1);
    return 0;
}

int pctlSend(const void *message, int length)
{
    u32 k1 = pspSdkGetK1();
    int r = 0, intr;

    pspSdkSetK1(0);
    if (message == NULL || length < PCTL_HDR_SIZE || length > TXQ_SIZE ||
        !user_range_ok(k1, message, (u32)length)) {
        pspSdkSetK1(k1);
        return ERR_ARG;
    }
    intr = pspSdkDisableInterrupts();
    if (g_txq_count >= TXQ_SLOTS) {
        r = ERR_BUSY;
    } else {
        int at = (g_txq_head + g_txq_count) % TXQ_SLOTS;
        memcpy(g_txq[at], message, length);
        g_txq_len[at] = length;
        g_txq_count++;
    }
    pspSdkEnableInterrupts(intr);
    if (r == 0)
        sceKernelSetEventFlag(g_ev_tx, EV_KICK);
    pspSdkSetK1(k1);
    return r;
}

int pctlRecvSubmit(void *buffer, int size)
{
    u32 k1 = pspSdkGetK1();
    int r = 0, intr;

    pspSdkSetK1(0);
    if (buffer == NULL || size <= 0 || ((u32)buffer & 63) || (size & 63) ||
        !user_range_ok(k1, buffer, (u32)size)) {
        pspSdkSetK1(k1);
        return ERR_ARG;
    }
    intr = pspSdkDisableInterrupts();
    if (g_rx_count >= 2) {
        r = ERR_BUSY;
    } else {
        RxSlot *s = &g_rx[(g_rx_head + g_rx_count) % 2];
        s->buf = buffer;
        s->size = size;
        s->result = 0;
        s->state = SLOT_QUEUED;
        g_rx_count++;
    }
    pspSdkEnableInterrupts(intr);
    if (r == 0)
        sceKernelSetEventFlag(g_ev_rx, EV_KICK);
    pspSdkSetK1(k1);
    return r;
}

int pctlRecvWait(int timeout_us)
{
    u32 k1 = pspSdkSetK1(0);
    u32 start = sceKernelGetSystemTimeLow();
    int r = 0;

    for (;;) {
        RxSlot *s;
        u32 elapsed, got;
        SceUInt to;

        if (g_rx_count == 0) {
            r = ERR_ARG;
            break;
        }
        s = &g_rx[g_rx_head];
        if (s->state == SLOT_DONE) {
            int intr = pspSdkDisableInterrupts();
            r = s->result;
            s->state = SLOT_FREE;
            g_rx_head = (g_rx_head + 1) % 2;
            g_rx_count--;
            pspSdkEnableInterrupts(intr);
            break;
        }
        elapsed = sceKernelGetSystemTimeLow() - start;
        if ((int)elapsed >= timeout_us)
            break;
        to = (SceUInt)(timeout_us - (int)elapsed);
        if (sceKernelWaitEventFlag(g_ev_user, EV_SLOT, PSP_EVENT_WAITOR | PSP_EVENT_WAITCLEAR,
                                   &got, &to) < 0)
            break;
    }
    pspSdkSetK1(k1);
    return r;
}

int pctlRecvCancel(void)
{
    u32 k1 = pspSdkSetK1(0);
    int i, intr;

    if (g_rx_thid >= 0) {
        g_rx_cancel = 1;
        drv_cancel_rx();
        sceKernelSetEventFlag(g_ev_rx, EV_KICK);
    } else {
        intr = pspSdkDisableInterrupts();
        for (i = 0; i < 2; i++)
            if (g_rx[i].state == SLOT_QUEUED)
                finish(&g_rx[i], ERR_CANCELLED);
        pspSdkEnableInterrupts(intr);
    }
    pspSdkSetK1(k1);
    return 0;
}

int pctlSetBacklight(int on)
{
    u32 k1 = pspSdkSetK1(0);
    int level = 0, unk = 0;

    if (!on) {
        sceDisplayGetBrightness(&level, &unk);
        if (level > 0)
            g_saved_brightness = level;
        sceDisplaySetBrightness(0, 0);
    } else if (g_saved_brightness > 0) {
        sceDisplaySetBrightness(g_saved_brightness, 0);
        g_saved_brightness = -1;
    }
    pspSdkSetK1(k1);
    return 0;
}

/* The buttons as the system sees them, HOME and the screen button among them. */
unsigned int pctlSystemButtons(void)
{
    u32 k1 = pspSdkSetK1(0);
    SceCtrlData pad;

    memset(&pad, 0, sizeof(pad));
    sceCtrlPeekBufferPositive(&pad, 1);
    pspSdkSetK1(k1);
    return pad.Buttons;
}

/* ---- the module -------------------------------------------------------------------------- */

int module_start(SceSize args, void *argp)
{
    int r;

    (void)args; (void)argp;
    memset(&g_st, 0, sizeof(g_st));
    g_st.size = sizeof(g_st);
    g_st.rx_chunk = RX_CHUNK_FIRST;
    g_st.model = sceKernelGetModel();
    g_ev_rx = sceKernelCreateEventFlag("PSPControllerRx", PSP_EVENT_WAITMULTIPLE, 0, NULL);
    g_ev_tx = sceKernelCreateEventFlag("PSPControllerTx", PSP_EVENT_WAITMULTIPLE, 0, NULL);
    g_ev_user = sceKernelCreateEventFlag("PSPControllerApp", PSP_EVENT_WAITMULTIPLE, 0, NULL);
    if (g_ev_rx < 0 || g_ev_tx < 0 || g_ev_user < 0) {
        note_error("sceKernelCreateEventFlag", g_ev_rx < 0 ? g_ev_rx : (g_ev_tx < 0 ? g_ev_tx : g_ev_user));
        return 0;
    }
    /* Registering only tells the bus driver about us; nothing starts before pctlStart(). The
       module stays loaded even if this fails, so the app can read why. */
    r = drv_register();
    if (r < 0) {
        note_error("sceUsbbdRegister", r);
        return 0;
    }
    g_registered = 1;
    return 0;
}

int module_stop(SceSize args, void *argp)
{
    (void)args; (void)argp;
    pctlStop();
    if (g_registered)
        drv_unregister();
    g_registered = 0;
    return 0;
}
