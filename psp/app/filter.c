/*
 * The buttons before they go to the PC. See filter.h.
 */
#include "filter.h"
#include "../common/pctl_proto.h"

void filter_reset(InputFilter *f)
{
    f->prev = 0;
    f->swallowed = 0;
    f->menu = 0;
}

void filter_set_menu(InputFilter *f, int open)
{
    f->menu = open ? 1 : 0;
    f->swallowed |= f->prev;
}

FilterOut filter_step(InputFilter *f, uint32_t raw)
{
    FilterOut out = { 0, 0, 0, 0 };
    uint32_t pressed;

    raw &= PCTL_BTN_ALL;
    pressed = raw & ~f->prev;
    f->prev = raw;
    out.pressed = pressed;

    /* A button that was let go may reach the PC again. */
    f->swallowed &= raw;

    if ((pressed & PCTL_BTN_START) && (raw & PCTL_BTN_SELECT) && !(f->swallowed & PCTL_BTN_SELECT)) {
        f->menu = !f->menu;
        f->swallowed |= raw;    /* SELECT, START and whatever else is held                     */
        out.menu_changed = 1;
    }
    if (!f->menu) {
        uint32_t passed = raw & ~f->swallowed;
        out.buttons = passed;
        out.downs = pressed & passed;
    }
    return out;
}
