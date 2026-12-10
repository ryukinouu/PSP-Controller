/*
 * CPU drawing into the PSP's 16-bit pictures. See draw.h.
 */
#include <math.h>
#include <string.h>
#include "draw.h"

uint16_t draw_mix(uint16_t a, uint16_t b, int t)
{
    int ab = a >> 11, ag = (a >> 5) & 63, ar = a & 31;
    int bb = b >> 11, bg = (b >> 5) & 63, br = b & 31;

    if (t <= 0)
        return a;
    if (t >= 256)
        return b;
    ar += ((br - ar) * t) >> 8;
    ag += ((bg - ag) * t) >> 8;
    ab += ((bb - ab) * t) >> 8;
    return (uint16_t)((ab << 11) | (ag << 5) | ar);
}

static int clip(const Canvas *c, int *x, int *y, int *w, int *h)
{
    if (*x < 0) { *w += *x; *x = 0; }
    if (*y < 0) { *h += *y; *y = 0; }
    if (*x + *w > c->w) *w = c->w - *x;
    if (*y + *h > c->h) *h = c->h - *y;
    return *w > 0 && *h > 0;
}

static void plot(Canvas *c, int x, int y, uint16_t colour, int alpha)
{
    uint16_t *p;

    if (x < 0 || y < 0 || x >= c->w || y >= c->h || alpha <= 0)
        return;
    p = c->px + y * c->stride + x;
    *p = alpha >= 256 ? colour : draw_mix(*p, colour, alpha);
}

void draw_clear(Canvas *c, uint16_t colour)
{
    draw_rect(c, 0, 0, c->w, c->h, colour);
}

void draw_rect(Canvas *c, int x, int y, int w, int h, uint16_t colour)
{
    int i, j;

    if (!clip(c, &x, &y, &w, &h))
        return;
    for (j = 0; j < h; j++) {
        uint16_t *row = c->px + (y + j) * c->stride + x;
        for (i = 0; i < w; i++)
            row[i] = colour;
    }
}

void draw_blend(Canvas *c, int x, int y, int w, int h, uint16_t colour, int alpha)
{
    int i, j;

    if (!clip(c, &x, &y, &w, &h))
        return;
    for (j = 0; j < h; j++) {
        uint16_t *row = c->px + (y + j) * c->stride + x;
        for (i = 0; i < w; i++)
            row[i] = draw_mix(row[i], colour, alpha);
    }
}

/* Coverage (0..256) of pixel (px, py) by a rounded rectangle. */
static int round_cover(int px, int py, int x, int y, int w, int h, int r)
{
    float cx, cy, dx, dy, d, cov;

    if (px < x + r)
        cx = (float)(x + r);
    else if (px >= x + w - r)
        cx = (float)(x + w - r);
    else
        return 256;
    if (py < y + r)
        cy = (float)(y + r);
    else if (py >= y + h - r)
        cy = (float)(y + h - r);
    else
        return 256;
    dx = (float)px + 0.5f - cx;
    dy = (float)py + 0.5f - cy;
    d = sqrtf(dx * dx + dy * dy);
    cov = (float)r + 0.5f - d;
    if (cov <= 0.0f)
        return 0;
    if (cov >= 1.0f)
        return 256;
    return (int)(cov * 256.0f);
}

void draw_round_blend(Canvas *c, int x, int y, int w, int h, int r, uint16_t colour, int alpha)
{
    int i, j;

    if (r * 2 > w) r = w / 2;
    if (r * 2 > h) r = h / 2;
    /* The middle band without corners, then the corner rows pixel by pixel. */
    for (j = 0; j < h; j++) {
        int py = y + j;
        if (py < 0 || py >= c->h)
            continue;
        if (j >= r && j < h - r) {
            draw_blend(c, x, py, w, 1, colour, alpha);
            continue;
        }
        for (i = 0; i < w; i++) {
            int cov = round_cover(x + i, py, x, y, w, h, r);
            plot(c, x + i, py, colour, (cov * alpha) >> 8);
        }
    }
}

void draw_round(Canvas *c, int x, int y, int w, int h, int r, uint16_t colour)
{
    draw_round_blend(c, x, y, w, h, r, colour, 256);
}

void draw_ring(Canvas *c, int cx16, int cy16, int r16, int width16, uint16_t colour)
{
    float cx = cx16 / 16.0f, cy = cy16 / 16.0f, r = r16 / 16.0f, half = width16 / 32.0f;
    int x0 = (int)(cx - r - half - 1), x1 = (int)(cx + r + half + 1);
    int y0 = (int)(cy - r - half - 1), y1 = (int)(cy + r + half + 1);
    int x, y;

    for (y = y0; y <= y1; y++) {
        for (x = x0; x <= x1; x++) {
            float dx = x + 0.5f - cx, dy = y + 0.5f - cy;
            float d = fabsf(sqrtf(dx * dx + dy * dy) - r);
            float cov = half + 0.5f - d;
            if (cov > 0.0f)
                plot(c, x, y, colour, cov >= 1.0f ? 256 : (int)(cov * 256.0f));
        }
    }
}

void draw_disc(Canvas *c, int cx16, int cy16, int r16, uint16_t colour)
{
    float cx = cx16 / 16.0f, cy = cy16 / 16.0f, r = r16 / 16.0f;
    int x0 = (int)(cx - r - 1), x1 = (int)(cx + r + 1), y0 = (int)(cy - r - 1), y1 = (int)(cy + r + 1);
    int x, y;

    for (y = y0; y <= y1; y++) {
        for (x = x0; x <= x1; x++) {
            float dx = x + 0.5f - cx, dy = y + 0.5f - cy;
            float cov = r + 0.5f - sqrtf(dx * dx + dy * dy);
            if (cov > 0.0f)
                plot(c, x, y, colour, cov >= 1.0f ? 256 : (int)(cov * 256.0f));
        }
    }
}

void draw_line(Canvas *c, int x0_16, int y0_16, int x1_16, int y1_16, int width16, uint16_t colour)
{
    float ax = x0_16 / 16.0f, ay = y0_16 / 16.0f, bx = x1_16 / 16.0f, by = y1_16 / 16.0f;
    float half = width16 / 32.0f, dx = bx - ax, dy = by - ay, len2 = dx * dx + dy * dy;
    int minx = (int)((ax < bx ? ax : bx) - half - 1), maxx = (int)((ax > bx ? ax : bx) + half + 1);
    int miny = (int)((ay < by ? ay : by) - half - 1), maxy = (int)((ay > by ? ay : by) + half + 1);
    int x, y;

    for (y = miny; y <= maxy; y++) {
        for (x = minx; x <= maxx; x++) {
            float px = x + 0.5f - ax, py = y + 0.5f - ay;
            float u = len2 > 0.0f ? (px * dx + py * dy) / len2 : 0.0f, ex, ey, cov;
            if (u < 0.0f) u = 0.0f;
            if (u > 1.0f) u = 1.0f;
            ex = px - u * dx;
            ey = py - u * dy;
            cov = half + 0.5f - sqrtf(ex * ex + ey * ey);
            if (cov > 0.0f)
                plot(c, x, y, colour, cov >= 1.0f ? 256 : (int)(cov * 256.0f));
        }
    }
}

/* ---- text -------------------------------------------------------------------------------- */

/* The next code point of UTF-8 text; malformed bytes come out as '?'. */
static unsigned next_char(const char **s)
{
    const unsigned char *p = (const unsigned char *)*s;
    unsigned ch = *p++;

    if (ch >= 0xF0 && (p[0] & 0xC0) == 0x80 && (p[1] & 0xC0) == 0x80 && (p[2] & 0xC0) == 0x80) {
        ch = ((ch & 7) << 18) | ((p[0] & 63) << 12) | ((p[1] & 63) << 6) | (p[2] & 63);
        p += 3;
    } else if (ch >= 0xE0 && (p[0] & 0xC0) == 0x80 && (p[1] & 0xC0) == 0x80) {
        ch = ((ch & 15) << 12) | ((p[0] & 63) << 6) | (p[1] & 63);
        p += 2;
    } else if (ch >= 0xC0 && (p[0] & 0xC0) == 0x80) {
        ch = ((ch & 31) << 6) | (p[0] & 63);
        p += 1;
    } else if (ch >= 0x80) {
        ch = '?';
    }
    *s = (const char *)p;
    return ch;
}

static const Glyph *find_glyph(const Font *f, unsigned ch)
{
    int lo = 0, hi = f->count - 1;

    while (lo <= hi) {
        int mid = (lo + hi) / 2;
        if (f->glyphs[mid].code == ch)
            return &f->glyphs[mid];
        if (f->glyphs[mid].code < ch)
            lo = mid + 1;
        else
            hi = mid - 1;
    }
    return ch == '?' ? NULL : find_glyph(f, '?');
}

static void draw_glyph(Canvas *c, const Font *f, const Glyph *g, int x, int y, uint16_t colour)
{
    const unsigned char *a = f->px + g->offset;
    int i, j;

    for (j = 0; j < g->h; j++)
        for (i = 0; i < g->w; i++) {
            int v = a[j * g->w + i];
            if (v)
                plot(c, x + g->x + i, y + g->y + j, colour, v == 255 ? 256 : v);
        }
}

/* Width in sixteenths of a pixel of up to `n` characters of `s` (n < 0: all). */
static int width16(const Font *f, const char *s, int n)
{
    int w = 0;

    while (*s && n-- != 0) {
        const Glyph *g = find_glyph(f, next_char(&s));
        if (g)
            w += g->adv16;
    }
    return w;
}

int draw_text_width(const Font *f, const char *s)
{
    return (width16(f, s, -1) + 15) / 16;
}

int draw_text(Canvas *c, const Font *f, int x, int y, const char *s, uint16_t colour)
{
    int pen16 = x * 16;

    while (*s) {
        const Glyph *g = find_glyph(f, next_char(&s));
        if (!g)
            continue;
        if (c)
            draw_glyph(c, f, g, (pen16 + 8) / 16, y, colour);
        pen16 += g->adv16;
    }
    return (pen16 + 15) / 16;
}

int draw_text_fit(Canvas *c, const Font *f, int x, int y, int max_w, const char *s, uint16_t colour)
{
    char buf[160];
    int len, ell;

    if (draw_text_width(f, s) <= max_w)
        return draw_text(c, f, x, y, s, colour);
    ell = draw_text_width(f, "\xE2\x80\xA6");
    len = (int)strlen(s);
    if (len > (int)sizeof(buf) - 4)
        len = (int)sizeof(buf) - 4;
    memcpy(buf, s, len);
    while (len > 0) {
        len--;
        while (len > 0 && ((unsigned char)buf[len] & 0xC0) == 0x80)
            len--;              /* not inside a character                                      */
        buf[len] = '\0';
        if (draw_text_width(f, buf) + ell <= max_w)
            break;
    }
    while (len > 0 && buf[len - 1] == ' ')
        buf[--len] = '\0';
    memcpy(buf + len, "\xE2\x80\xA6", 4);
    return draw_text(c, f, x, y, buf, colour);
}

int draw_text_wrap(Canvas *c, const Font *f, int x, int y, int max_w, int line_h, int max_lines,
                   const char *s, uint16_t colour)
{
    char line[200];
    int lines = 0;

    while (*s && lines < max_lines) {
        int best = 0, from = 0;

        while (*s == ' ')
            s++;
        /* Take words while they fit. */
        for (;;) {
            int end = from;
            while (s[end] && s[end] != ' ' && s[end] != '\n')
                end++;
            if (end >= (int)sizeof(line))
                break;
            memcpy(line, s, end);
            line[end] = '\0';
            if (best > 0 && draw_text_width(f, line) > max_w)
                break;
            best = end;
            if (s[end] != ' ')
                break;
            from = end + 1;
        }
        if (best == 0) {
            /* One word longer than the line: cut it. */
            while (s[best] && s[best] != ' ' && s[best] != '\n')
                best++;
            if (best >= (int)sizeof(line))
                best = (int)sizeof(line) - 1;
        }
        memcpy(line, s, best);
        line[best] = '\0';
        if (lines == max_lines - 1 && s[best] && s[best] != '\n') {
            if (c)
                draw_text_fit(c, f, x, y + lines * line_h, max_w, s, colour);
        } else if (c) {
            draw_text_fit(c, f, x, y + lines * line_h, max_w, line, colour);
        }
        lines++;
        s += best;
        if (*s == '\n')
            s++;
    }
    return lines;
}

/* ---- the PSP's button marks -------------------------------------------------------------- */

void draw_button(Canvas *c, int x, int y, int size, int button)
{
    int cx = x * 16 + size * 8, cy = y * 16 + size * 8, r = size * 8;
    int s = size * 16 * 22 / 100;       /* half the mark's size                                */
    int w = size * 16 / 10;             /* the mark's line                                     */

    if (w < 20)
        w = 20;
    draw_disc(c, cx, cy, r, COL_INK4);
    switch (button) {
    case BTN_CROSS:
        draw_line(c, cx - s, cy - s, cx + s, cy + s, w, RGB(0x8fb7ff));
        draw_line(c, cx - s, cy + s, cx + s, cy - s, w, RGB(0x8fb7ff));
        break;
    case BTN_CIRCLE:
        draw_ring(c, cx, cy, s + 4, w, RGB(0xff8f9a));
        break;
    case BTN_SQUARE:
        draw_line(c, cx - s, cy - s, cx + s, cy - s, w, RGB(0xf6a6e0));
        draw_line(c, cx + s, cy - s, cx + s, cy + s, w, RGB(0xf6a6e0));
        draw_line(c, cx + s, cy + s, cx - s, cy + s, w, RGB(0xf6a6e0));
        draw_line(c, cx - s, cy + s, cx - s, cy - s, w, RGB(0xf6a6e0));
        break;
    default:
        draw_line(c, cx, cy - s - 4, cx + s + 2, cy + s - 2, w, RGB(0x7fe0c4));
        draw_line(c, cx + s + 2, cy + s - 2, cx - s - 2, cy + s - 2, w, RGB(0x7fe0c4));
        draw_line(c, cx - s - 2, cy + s - 2, cx, cy - s - 4, w, RGB(0x7fe0c4));
        break;
    }
}

int draw_keycap(Canvas *c, const Font *f, int x, int y, const char *label)
{
    int tw = draw_text_width(f, label), w = tw + 12, h = f->height + 4;

    if (c) {
        draw_round(c, x, y, w, h, 5, COL_INK4);
        draw_text(c, f, x + 6, y + 2, label, COL_TEXT2);
    }
    return w;
}

void draw_image(Canvas *c, int x, int y, int w, int h, const uint16_t *px, const uint8_t *alpha)
{
    int i, j;

    for (j = 0; j < h; j++)
        for (i = 0; i < w; i++) {
            int a = alpha[j * w + i];
            if (a)
                plot(c, x + i, y + j, px[j * w + i], a == 255 ? 256 : a);
        }
}
