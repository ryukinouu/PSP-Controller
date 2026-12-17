/*
 * The screen (video.c).
 */
#ifndef PCTL_VIDEO_H
#define PCTL_VIDEO_H

#include <stdint.h>
#include "app.h"

void video_init(void);
/* Waits, if it must, until the buffer to draw into is no longer on screen. */
void video_wait_free(void);
/* Copies a 480x272 RGB565 picture (PIC_STRIDE pixels a row, in main memory) into it. */
void video_copy(const uint16_t *px);
/* The buffer being drawn into, to draw on top of the copy with the CPU. */
Canvas video_canvas(void);
/* Shows it from the next blank on. Returns when (now_us()) the middle of the screen shows it. */
uint32_t video_swap(void);
/* The three together. */
uint32_t video_show(const uint16_t *px);

#endif
