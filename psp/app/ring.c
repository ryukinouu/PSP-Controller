/*
 * The sound ring. See ring.h.
 */
#include <string.h>
#include "ring.h"

void ring_init(AudioRing *q, uint32_t *storage, uint32_t size, uint32_t start, uint32_t most)
{
    q->frames = storage;
    q->size = size;
    q->w = q->r = 0;
    q->start = start;
    q->most = most < size ? most : size;
    q->playing = 0;
    q->underruns = q->dropped = q->overflowed = 0;
}

uint32_t ring_level(const AudioRing *q)
{
    return q->w - q->r;
}

void ring_write(AudioRing *q, const uint32_t *frames, uint32_t n)
{
    uint32_t room = q->size - ring_level(q), i, w = q->w;

    if (n > room) {
        q->overflowed += n - room;
        n = room;
    }
    for (i = 0; i < n; i++)
        q->frames[(w + i) & (q->size - 1)] = frames[i];
    q->w = w + n;               /* published after the frames                                  */
}

void ring_clear(AudioRing *q)
{
    q->r = q->w;
    q->playing = 0;
}

uint32_t ring_read(AudioRing *q, uint32_t *out, uint32_t n)
{
    uint32_t level = ring_level(q), i, r;

    if (level > q->most) {
        q->dropped += level - q->start;
        q->r += level - q->start;
        level = q->start;
    }
    if (!q->playing) {
        if (level < q->start) {
            memset(out, 0, n * sizeof(*out));
            return 0;
        }
        q->playing = 1;
    }
    if (level < n) {
        /* Ran dry: play what there is, then gather again. */
        r = q->r;
        for (i = 0; i < level; i++)
            out[i] = q->frames[(r + i) & (q->size - 1)];
        memset(out + level, 0, (n - level) * sizeof(*out));
        q->r = r + level;
        q->playing = 0;
        q->underruns++;
        return level;
    }
    r = q->r;
    for (i = 0; i < n; i++)
        out[i] = q->frames[(r + i) & (q->size - 1)];
    q->r = r + n;
    return n;
}
