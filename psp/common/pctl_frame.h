/*
 * Applies FRAME messages (pctl_proto.h) to the picture. The PSP app does this for every frame
 * it receives; the PC app compiles the same file for its tests and its pretend PSP, so what is
 * checked on the PC is the code that runs on the PSP.
 */
#ifndef PCTL_FRAME_H
#define PCTL_FRAME_H

#include <stdint.h>
#include "pctl_proto.h"

#define PCTL_FRAME_OK           0
#define PCTL_FRAME_SHORT        (-1)    /* the message ends inside a header or a tile         */
#define PCTL_FRAME_FORMAT       (-2)    /* not a 480x272 frame of the PSP's 5650 pixels        */
#define PCTL_FRAME_TILE         (-3)    /* a tile index or kind that does not exist            */
#define PCTL_FRAME_RUNS         (-4)    /* runs that do not make exactly 256 pixels            */

typedef struct {
    uint32_t frame;
    uint32_t input_seq;
    uint32_t pc_time_ms;
    uint16_t tiles;
    uint8_t flags;
} pctl_frame_info;

/*
 * Applies the payload of one FRAME message (after its 8-byte header) to `picture`, a 480x272
 * picture in the PSP's 5650 pixels with `stride` pixels per row. Tiles are written as they are
 * read, so a damaged message can leave some applied: the caller asks for a key frame then.
 * `info` (may be NULL) receives the frame's header. Returns PCTL_FRAME_OK or one of the errors
 * above.
 */
int pctl_frame_apply(uint16_t *picture, int stride, const uint8_t *payload, uint32_t length,
                     pctl_frame_info *info);

#endif
