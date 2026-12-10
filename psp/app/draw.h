/*
 * Drawing on the CPU into the PSP's 16-bit pictures (5650: red in the low five bits, blue in
 * the high five): rectangles, rounded panels, text and the
 * PSP's button marks. Everything the app shows besides the PC's own picture is drawn here, then
 * put on the screen by the graphics chip (video.c). Plain C, so the tests can draw too.
 */
#ifndef PCTL_DRAW_H
#define PCTL_DRAW_H

#include <stdint.h>

typedef struct {
    uint16_t *px;               /* top-left pixel                                              */
    int stride;                 /* pixels per row                                              */
    int w, h;
} Canvas;

typedef struct {
    uint16_t code;              /* Unicode                                                     */
    uint32_t offset;            /* into the font's coverage bytes                              */
    uint8_t w, h;
    int8_t x, y;                /* from the pen, y from the top of the line                    */
    uint16_t adv16;             /* advance, in sixteenths of a pixel                           */
} Glyph;

typedef struct {
    const Glyph *glyphs;
    int count;
    const unsigned char *px;
    int ascent, descent, height;
} Font;

/* The PSP's 16-bit colour from 0xRRGGBB: red in bits 0-4, green in 5-10, blue in 11-15. */
#define RGB(c) ((uint16_t)((((c) >> 19) & 0x001F) | (((c) >> 5) & 0x07E0) | ((((c) & 0xFF) >> 3) << 11)))

/* Raven Suite's colours (raven-suite's src/theme.css) and the app's accent. */
#define COL_INK0    RGB(0x07080c)
#define COL_INK1    RGB(0x0b0d13)
#define COL_INK2    RGB(0x10131b)
#define COL_INK3    RGB(0x161a24)
#define COL_INK4    RGB(0x1e2330)
#define COL_TEXT    RGB(0xeef0f6)
#define COL_TEXT2   RGB(0xadb3c4)
#define COL_TEXT3   RGB(0x7d8498)
#define COL_OK      RGB(0x3ddc97)
#define COL_WARN    RGB(0xf5b942)
#define COL_DANGER  RGB(0xf4777a)
#define COL_ACCENT  RGB(0x2dd4bf)
#define COL_BLACK   RGB(0x000000)

enum { BTN_CROSS, BTN_CIRCLE, BTN_SQUARE, BTN_TRIANGLE };

uint16_t draw_mix(uint16_t a, uint16_t b, int t);   /* t = 0: a ... 256: b                   */

void draw_clear(Canvas *c, uint16_t colour);
void draw_rect(Canvas *c, int x, int y, int w, int h, uint16_t colour);
/* Darkens or tints: `alpha` 0..256 of `colour` over what is there. */
void draw_blend(Canvas *c, int x, int y, int w, int h, uint16_t colour, int alpha);
/* A filled rectangle with smooth rounded corners. */
void draw_round(Canvas *c, int x, int y, int w, int h, int r, uint16_t colour);
/* The same, `alpha` 0..256 over what is there. */
void draw_round_blend(Canvas *c, int x, int y, int w, int h, int r, uint16_t colour, int alpha);
/* A filled circle (centre and radius in pixels, may be fractional through *16 values). */
void draw_disc(Canvas *c, int cx16, int cy16, int r16, uint16_t colour);
/* A ring of `width16`/16 pixels. */
void draw_ring(Canvas *c, int cx16, int cy16, int r16, int width16, uint16_t colour);
/* A line with round ends, `width16`/16 pixels wide. */
void draw_line(Canvas *c, int x0_16, int y0_16, int x1_16, int y1_16, int width16, uint16_t colour);

/* Text from UTF-8. `y` is the top of the line. Returns the pen's x after it. */
int draw_text(Canvas *c, const Font *f, int x, int y, const char *s, uint16_t colour);
int draw_text_width(const Font *f, const char *s);
/* Text cut with an ellipsis to fit `max_w`. */
int draw_text_fit(Canvas *c, const Font *f, int x, int y, int max_w, const char *s, uint16_t colour);
/* Text wrapped at spaces into lines `max_w` wide, `line_h` apart; returns the lines drawn
   (at most `max_lines`). With c == NULL it only counts. */
int draw_text_wrap(Canvas *c, const Font *f, int x, int y, int max_w, int line_h, int max_lines,
                   const char *s, uint16_t colour);

/* A PSP button's mark (BTN_*) in a disc `size` pixels across, top-left at x, y. */
void draw_button(Canvas *c, int x, int y, int size, int button);
/* A key cap with a word on it ("SELECT", "HOME"); returns its width. */
int draw_keycap(Canvas *c, const Font *f, int x, int y, const char *label);

/* A 16-bit picture with an 8-bit alpha (the app's tile). */
void draw_image(Canvas *c, int x, int y, int w, int h, const uint16_t *px, const uint8_t *alpha);

#endif
