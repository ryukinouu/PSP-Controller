/*
 * FRAME messages applied to the picture. See pctl_frame.h and docs/protocol.md.
 */
#include <string.h>
#include "pctl_frame.h"

static uint16_t rd16(const uint8_t *p)
{
    return (uint16_t)(p[0] | (p[1] << 8));
}

static uint32_t rd32(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

/* Fills one 16x16 tile of the picture with `colour`. */
static void tile_fill(uint16_t *dst, int stride, uint16_t colour)
{
    uint32_t two = (uint32_t)colour | ((uint32_t)colour << 16);
    int y, x;

    for (y = 0; y < PCTL_TILE; y++) {
        uint32_t *row = (uint32_t *)(dst + y * stride);
        for (x = 0; x < PCTL_TILE / 2; x++)
            row[x] = two;
    }
}

/* Copies 256 little-endian pixels into one tile. */
static void tile_raw(uint16_t *dst, int stride, const uint8_t *src)
{
    int y;

    for (y = 0; y < PCTL_TILE; y++)
        memcpy(dst + y * stride, src + y * PCTL_TILE * 2, PCTL_TILE * 2);
}

/*
 * Decodes runs into one tile. The runs are in the tile's own order (row by row, 16 pixels a
 * row) and must make exactly 256 pixels within `n` bytes.
 */
static int tile_rle(uint16_t *dst, int stride, const uint8_t *src, uint32_t n)
{
    uint32_t at = 0;
    int pos = 0;

    while (pos < PCTL_TILE * PCTL_TILE) {
        uint8_t c;
        int count, i;

        if (at >= n)
            return PCTL_FRAME_RUNS;
        c = src[at++];
        if (c < 0x80) {
            count = c + 1;
            if (pos + count > PCTL_TILE * PCTL_TILE || at + (uint32_t)count * 2 > n)
                return PCTL_FRAME_RUNS;
            for (i = 0; i < count; i++, pos++, at += 2)
                dst[(pos >> 4) * stride + (pos & 15)] = rd16(src + at);
        } else {
            uint16_t colour;

            count = c - 0x7F;
            if (pos + count > PCTL_TILE * PCTL_TILE || at + 2 > n)
                return PCTL_FRAME_RUNS;
            colour = rd16(src + at);
            at += 2;
            for (i = 0; i < count; i++, pos++)
                dst[(pos >> 4) * stride + (pos & 15)] = colour;
        }
    }
    return at == n ? PCTL_FRAME_OK : PCTL_FRAME_RUNS;
}

/* A palette tile: `count` colours, then an index per pixel (`bits` 4 or 8). */
static int tile_pal(uint16_t *dst, int stride, const uint8_t *src, int count, int bits)
{
    uint16_t colours[256];
    const uint8_t *idx = src + count * 2;
    int i, x, y;

    for (i = 0; i < count; i++)
        colours[i] = rd16(src + i * 2);
    for (y = 0; y < PCTL_TILE; y++, dst += stride)
        for (x = 0; x < PCTL_TILE; x++) {
            int at = y * PCTL_TILE + x;
            int k = bits == 8 ? idx[at] : (idx[at >> 1] >> ((at & 1) * 4)) & 15;
            if (k >= count)
                return PCTL_FRAME_TILE;
            dst[x] = colours[k];
        }
    return PCTL_FRAME_OK;
}

int pctl_frame_apply(uint16_t *picture, int stride, const uint8_t *payload, uint32_t length,
                     pctl_frame_info *info)
{
    uint32_t at = PCTL_FRAME_HDR_SIZE;
    uint16_t tiles, t;

    if (length < PCTL_FRAME_HDR_SIZE)
        return PCTL_FRAME_SHORT;
    if (rd16(payload + 12) != 480 || rd16(payload + 14) != 272 ||
        payload[18] != PCTL_PIXEL_PSP5650)
        return PCTL_FRAME_FORMAT;
    tiles = rd16(payload + 16);
    if (info) {
        info->frame = rd32(payload + 0);
        info->input_seq = rd32(payload + 4);
        info->pc_time_ms = rd32(payload + 8);
        info->tiles = tiles;
        info->flags = payload[19];
    }

    for (t = 0; t < tiles; t++) {
        uint16_t index;
        uint8_t kind, extra;
        uint16_t *dst;

        if (at + 4 > length)
            return PCTL_FRAME_SHORT;
        index = rd16(payload + at);
        kind = payload[at + 2];
        extra = payload[at + 3];
        if (index >= PCTL_TILES)
            return PCTL_FRAME_TILE;
        dst = picture + (index / PCTL_TILES_X) * PCTL_TILE * stride + (index % PCTL_TILES_X) * PCTL_TILE;
        at += 4;

        switch (kind) {
        case PCTL_TILE_FILL:
            if (at + 4 > length)
                return PCTL_FRAME_SHORT;
            tile_fill(dst, stride, rd16(payload + at));
            at += 4;
            break;
        case PCTL_TILE_RAW:
            if (at + PCTL_TILE * PCTL_TILE * 2 > length)
                return PCTL_FRAME_SHORT;
            tile_raw(dst, stride, payload + at);
            at += PCTL_TILE * PCTL_TILE * 2;
            break;
        case PCTL_TILE_RLE: {
            uint32_t n;
            int r;

            if (at + 2 > length)
                return PCTL_FRAME_SHORT;
            n = rd16(payload + at);
            at += 2;
            if (at + n > length)
                return PCTL_FRAME_SHORT;
            r = tile_rle(dst, stride, payload + at, n);
            if (r != PCTL_FRAME_OK)
                return r;
            at += (n + 1) & ~1u;
            break;
        }
        case PCTL_TILE_PAL4:
        case PCTL_TILE_PAL8: {
            int bits = kind == PCTL_TILE_PAL4 ? 4 : 8;
            int count = bits == 4 ? extra : extra + 1;
            uint32_t size = (uint32_t)count * 2 + (bits == 4 ? 128 : 256);
            int r;

            if (count < 1 || count > (bits == 4 ? 16 : 256))
                return PCTL_FRAME_TILE;
            if (at + size > length)
                return PCTL_FRAME_SHORT;
            r = tile_pal(dst, stride, payload + at, count, bits);
            if (r != PCTL_FRAME_OK)
                return r;
            at += size;
            break;
        }
        default:
            return PCTL_FRAME_TILE;
        }
    }
    return PCTL_FRAME_OK;
}
