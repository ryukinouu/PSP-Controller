/*
 * Playing the game's sound: 16-bit stereo at 44.1 kHz, the rate of the PSP's own channels, in
 * blocks of 512 sample frames (11.6 ms) from the ring the link fills (ring.h).
 */
#include <pspkernel.h>
#include <pspaudio.h>
#include "audio.h"

static uint32_t g_store[AUDIO_RING_FRAMES];
static uint32_t __attribute__((aligned(64))) g_block[2][AUDIO_BLOCK];
static volatile int g_clear;

void audio_init(void)
{
    /* Start at 3 blocks waiting (35 ms); past 12 (139 ms), catch up. */
    ring_init(&g_app.ring, g_store, AUDIO_RING_FRAMES, 3 * AUDIO_BLOCK, 12 * AUDIO_BLOCK);
}

void audio_clear(void)
{
    g_clear = 1;
}

int audio_thread(SceSize args, void *argp)
{
    int ch, b = 0, idle = 0;

    (void)args; (void)argp;
    ch = sceAudioChReserve(PSP_AUDIO_NEXT_CHANNEL, AUDIO_BLOCK, PSP_AUDIO_FORMAT_STEREO);
    if (ch < 0) {
        g_app.audio_ok = 0;
        return 0;
    }
    g_app.audio_ok = 1;
    while (!g_app.quit) {
        uint32_t got;

        if (g_clear) {
            ring_clear(&g_app.ring);
            g_clear = 0;
        }
        got = ring_read(&g_app.ring, g_block[b], AUDIO_BLOCK);
        if (got == 0 && !g_app.ring.playing) {
            /* Nothing to play: look again soon, without keeping the channel busy. */
            if (++idle > 50) {
                sceKernelDelayThread(10 * 1000);
                continue;
            }
        } else {
            idle = 0;
        }
        sceAudioOutputPannedBlocking(ch, PSP_AUDIO_VOLUME_MAX, PSP_AUDIO_VOLUME_MAX, g_block[b]);
        b ^= 1;
    }
    sceAudioChRelease(ch);
    return 0;
}
