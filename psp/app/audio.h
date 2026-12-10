/*
 * The sound (audio.c).
 */
#ifndef PCTL_AUDIO_H
#define PCTL_AUDIO_H

#include <pspkernel.h>
#include "app.h"

void audio_init(void);
/* Forgets the sound waiting (a new session). */
void audio_clear(void);
int audio_thread(SceSize args, void *argp);

#endif
