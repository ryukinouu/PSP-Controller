/*
 * The sound waiting to be played: 16-bit stereo sample frames in a ring, written by the thread
 * that receives them and read by the one that plays them (one of each, no lock).
 *
 * Playing starts once `start` frames are waiting, so a late message does not cut the sound;
 * when more than `most` are waiting (the PC sent faster than the PSP plays, or the sound fell
 * behind), the oldest are dropped down to `start` again, which keeps the delay small.
 *
 * Plain C, tested on the PC.
 */
#ifndef PCTL_RING_H
#define PCTL_RING_H

#include <stdint.h>

typedef struct {
    uint32_t *frames;           /* one stereo sample frame each                                */
    uint32_t size;              /* a power of two                                              */
    volatile uint32_t w, r;     /* counts of frames written and read                           */
    uint32_t start, most;
    int playing;
    uint32_t underruns, dropped, overflowed;
} AudioRing;

void ring_init(AudioRing *q, uint32_t *storage, uint32_t size, uint32_t start, uint32_t most);
/* Frames waiting. */
uint32_t ring_level(const AudioRing *q);
/* Adds `n` frames (writer). What does not fit is left out and counted. */
void ring_write(AudioRing *q, const uint32_t *frames, uint32_t n);
/* Fills `out` with `n` frames to play (reader): the sound, or silence while it is gathering.
   Returns the frames of real sound in it. */
uint32_t ring_read(AudioRing *q, uint32_t *out, uint32_t n);
/* Forgets everything waiting (reader side only, or when nothing else uses the ring). */
void ring_clear(AudioRing *q);

#endif
