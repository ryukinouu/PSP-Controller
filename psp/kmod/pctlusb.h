/*
 * pctlusb.prx: PSP-Controller's USB device on the PSP. A kernel module that the app loads from
 * its own folder; it owns the USB port while the app runs and gives the app calls to send and
 * receive messages (pctl_proto.h). See docs/protocol.md and README.md.
 */
#ifndef PCTLUSB_H
#define PCTLUSB_H

#include <stdint.h>
#include "../common/pctl_proto.h"

#define PCTLUSB_MODULE_NAME     "PSPControllerUSB"
#define PCTLUSB_DRIVER_NAME     "PSPControllerDriver"

/* The other Raven Suite apps' kernel modules and USB drivers on the PSP. */
#define PCTLUSB_PROJECTOR_MODULE "PSPProjector"
#define PCTLUSB_PROJECTOR_DRIVER "PSPProjectorDriver"
#define PCTLUSB_CONNECT_MODULE  "PSPConnectUSBLink"
#define PCTLUSB_CONNECT_DRIVER  "PSPConnectUSBLink"
#define PCTLUSB_CONNECT_STARTER "usblink_auto"   /* the thread that brings its USB up */

/* Where starting has got to. */
#define PCTLUSB_PHASE_IDLE              0
#define PCTLUSB_PHASE_WAIT_PROJECTOR    1   /* PSP-Projector's plugin is still bringing USB up  */
#define PCTLUSB_PHASE_WAIT_CONNECT      2   /* PSP-Connect's plugin is still bringing USB up    */
#define PCTLUSB_PHASE_STARTING          3
#define PCTLUSB_PHASE_RUNNING           4
#define PCTLUSB_PHASE_FAILED            5

/* Other apps' modules seen loaded. */
#define PCTLUSB_FOUND_PROJECTOR         0x01
#define PCTLUSB_FOUND_CONNECT           0x02

typedef struct {
    uint32_t size;              /* sizeof(PctlUsbStatus)                                       */
    int32_t phase;              /* PCTLUSB_PHASE_*                                             */
    int32_t attached;           /* the PC has the device configured                            */
    uint32_t generation;        /* counts attaches                                             */
    int32_t speed;              /* PCTL_SPEED_* of the last attach                             */
    uint32_t usb_state;         /* sceUsbGetState()                                            */
    uint32_t found;             /* PCTLUSB_FOUND_*                                             */
    uint32_t takeover;          /* PCTL_TAKEOVER_*: whose USB function was stopped             */
    int32_t model;              /* sceKernelGetModel()                                         */
    int32_t error;              /* the first error while starting, 0 if none                   */
    char error_where[24];       /* which call gave it                                          */
    uint32_t rx_chunk;          /* bytes per receive request                                   */
    uint32_t rx_messages, rx_bytes, rx_errors;
    uint32_t tx_messages, tx_errors;
    uint32_t ctrl_requests;     /* control requests seen (Windows asking for its descriptors) */
    uint32_t os_descriptors;    /* of those, answered with Microsoft OS descriptors            */
} PctlUsbStatus;

/* All return a negative number on failure. Callable from the app (user mode). */

/* Starts bringing USB up in the background; pctlGetStatus() follows it. */
int pctlStart(void);
/* Takes USB down and gives the port back to whoever had it. */
int pctlStop(void);
int pctlGetStatus(PctlUsbStatus *out);
/* The newest controls. A previous one the PC has not taken yet is replaced, its `downs` kept. */
int pctlPostInput(const pctl_input *input);
/* Queues one whole message (header and payload, at most 256 bytes) for the PC. */
int pctlSend(const void *message, int length);
/* Hands over a buffer (64-byte aligned, a multiple of 64 long) for the next message from the
   PC. Two can wait at a time; they are filled in the order they were given. */
int pctlRecvSubmit(void *buffer, int size);
/* Waits for the oldest buffer handed over: its message's length, 0 if `timeout_us` passed
   first (it stays handed over), or < 0 if it failed (it is handed back). */
int pctlRecvWait(int timeout_us);
/* Hands back every buffer at once (each then fails in pctlRecvWait). */
int pctlRecvCancel(void);
/* 0: the screen's backlight off, 1: on again at its brightness before. */
int pctlSetBacklight(int on);
/* The buttons as the system sees them: also HOME (0x10000) and the screen button (0x400000). */
unsigned int pctlSystemButtons(void);

#endif
