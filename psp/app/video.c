/*
 * Putting pictures on the PSP's screen with its graphics chip. Two 16-bit (5650) frame
 * buffers in video memory: a picture is copied into the one not on screen by the graphics
 * chip, then that one is shown from the next vertical blank on, so a picture is never seen
 * half drawn. Nothing waits for a blank unless the buffer to draw into is still on screen.
 */
#include <pspkernel.h>
#include <pspdisplay.h>
#include <pspgu.h>
#include <string.h>
#include "video.h"

#define VRAM_CACHED     0x04000000u
#define VRAM_UNCACHED   0x44000000u
#define FB_BYTES        (PIC_STRIDE * PIC_H * 2)

static unsigned int __attribute__((aligned(16))) g_list[1024];
static void *g_draw;                    /* the buffer drawn into, as an offset in video memory */
static int g_swapped;
static unsigned int g_swap_vcount;

void video_init(void)
{
    sceGuInit();
    sceGuStart(GU_DIRECT, g_list);
    sceGuDrawBuffer(GU_PSM_5650, (void *)0, PIC_STRIDE);
    sceGuDispBuffer(PIC_W, PIC_H, (void *)FB_BYTES, PIC_STRIDE);
    sceGuDepthBuffer((void *)(2 * FB_BYTES), PIC_STRIDE);
    sceGuOffset(2048 - PIC_W / 2, 2048 - PIC_H / 2);
    sceGuViewport(2048, 2048, PIC_W, PIC_H);
    sceGuScissor(0, 0, PIC_W, PIC_H);
    sceGuEnable(GU_SCISSOR_TEST);
    sceGuDisable(GU_DEPTH_TEST);
    sceGuClearColor(0);
    sceGuClear(GU_COLOR_BUFFER_BIT);
    sceGuFinish();
    sceGuSync(0, 0);
    sceDisplayWaitVblankStart();
    sceGuDisplay(GU_TRUE);
    guSwapBuffersBehaviour(PSP_DISPLAY_SETBUF_NEXTFRAME);
    g_draw = (void *)0;
    g_swapped = 0;
}

void video_wait_free(void)
{
    /* The buffer to draw into was on screen until the blank after the last swap. */
    if (g_swapped && sceDisplayGetVcount() == g_swap_vcount)
        sceDisplayWaitVblankStart();
}

void video_copy(const uint16_t *px)
{
    sceKernelDcacheWritebackAll();
    sceGuStart(GU_DIRECT, g_list);
    sceGuCopyImage(GU_PSM_5650, 0, 0, PIC_W, PIC_H, PIC_STRIDE, (void *)px, 0, 0, PIC_STRIDE,
                   (void *)(VRAM_CACHED + (unsigned int)g_draw));
    sceGuTexSync();
    sceGuFinish();
    sceGuSync(0, 0);
}

Canvas video_canvas(void)
{
    Canvas c;

    c.px = (uint16_t *)(VRAM_UNCACHED + (unsigned int)g_draw);
    c.stride = PIC_STRIDE;
    c.w = PIC_W;
    c.h = PIC_H;
    return c;
}

uint32_t video_swap(void)
{
    int line = sceDisplayGetCurrentHcount();
    uint32_t now = now_us();
    int lines;

    g_swap_vcount = sceDisplayGetVcount();
    g_draw = sceGuSwapBuffers();
    g_swapped = 1;
    /* When the middle of the screen will show it: the next blank (line 272 of 286), the
       blank itself, then half the screen. A line takes about 58 microseconds. */
    lines = (line < 272 ? 286 - line : 572 - line) + 136;
    return now + (uint32_t)lines * 58u;
}

uint32_t video_show(const uint16_t *px)
{
    video_wait_free();
    video_copy(px);
    return video_swap();
}
