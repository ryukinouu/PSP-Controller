/*
 * What becomes of the PSP's buttons before they go to the PC.
 *
 * SELECT + START opens PSP-Controller's menu on the PSP (and closes it). START pressed while
 * SELECT is down never reaches the PC, and neither do SELECT and whatever else is held then:
 * each stays away from the PC until it is let go. While the menu is open nothing goes to the
 * PC. SELECT itself does go to the PC: the PC gives it its key only when it is let go without
 * another button pressed meanwhile (or held a while), so SELECT can also be a modifier there
 * (SELECT + L, SELECT + R) and opening the menu presses no key in the game.
 *
 * Plain C, tested on the PC (src-tauri/src/psp.rs).
 */
#ifndef PCTL_FILTER_H
#define PCTL_FILTER_H

#include <stdint.h>

typedef struct {
    uint32_t prev;              /* the buttons at the step before                             */
    uint32_t swallowed;         /* kept from the PC until let go                               */
    int menu;                   /* the menu is open: nothing goes to the PC                    */
} InputFilter;

typedef struct {
    uint32_t buttons;           /* held, as the PC is to see them                              */
    uint32_t downs;             /* went down at this step, as the PC is to see them            */
    uint32_t pressed;           /* went down at this step, unfiltered (for the menu)           */
    int menu_changed;           /* the menu opened or closed at this step                      */
} FilterOut;

void filter_reset(InputFilter *f);
/* One step with the buttons held now (pctl_proto.h's PCTL_BTN_* bits). */
FilterOut filter_step(InputFilter *f, uint32_t raw);
/* Opens or closes the menu from the app (its "Back to the game"). Held buttons are kept from
   the PC until let go. */
void filter_set_menu(InputFilter *f, int open);

#endif
