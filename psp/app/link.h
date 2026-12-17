/*
 * Talking to the PC (link.c) and reading the buttons (input.c).
 */
#ifndef PCTL_LINK_H
#define PCTL_LINK_H

#include <pspkernel.h>
#include "app.h"

/* The PC's picture as it stands: 480x272 in the PSP's 5650, PIC_STRIDE pixels a row. */
extern uint16_t g_picture[PIC_STRIDE * PIC_H];

void link_init(void);
int link_rx_thread(SceSize args, void *argp);
int input_thread(SceSize args, void *argp);

void link_lock_picture(void);
void link_unlock_picture(void);
/* Waits up to `timeout_us` for a picture newer than the last one taken. 1 if there is one. */
int link_wait_picture(uint32_t timeout_us);

/* The PC is no longer there (cable out, another connection). */
void link_lost(void);
/* The main thread put `frame` on the screen; the middle of the screen shows it at `when`. */
void link_shown(uint32_t frame, uint32_t when);
/* Once a second: tells the PC what the PSP saw. */
void link_send_stats(void);

/* The menu's choice, carried out (input.c calls it). */
void menu_choose(int item);
void menu_close(void);

#endif
