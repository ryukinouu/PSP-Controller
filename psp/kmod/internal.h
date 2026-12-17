/*
 * What driver.c and main.c share.
 */
#ifndef PCTLUSB_INTERNAL_H
#define PCTLUSB_INTERNAL_H

#include <pspkernel.h>
#include "pctlusb.h"

/* Bits of g_ev_rx and g_ev_tx (attach, detach and stop are raised on both). */
#define EV_ATTACH       0x0001
#define EV_DETACH       0x0002
#define EV_DONE         0x0004  /* the thread's request finished                               */
#define EV_KICK         0x0008  /* something to send; a buffer handed over or taken back       */
#define EV_STOP         0x0010
/* Bit of g_ev_user. */
#define EV_SLOT         0x0001  /* a receive buffer is finished                                */

extern SceUID g_ev_rx, g_ev_tx, g_ev_user;
extern PctlUsbStatus g_st;

int drv_register(void);
int drv_unregister(void);
int drv_send(const void *data, int size);
int drv_send_result(int *sent);
int drv_recv(void *data, int size);
int drv_recv_result(int *received);
void drv_cancel_tx(void);
void drv_cancel_rx(void);

#endif
