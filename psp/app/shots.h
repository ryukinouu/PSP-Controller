/*
 * The screen tour for tests (shots.c): with an autotest.txt in the app's folder, the app draws
 * each of its screens with made-up states, saves them as BMP files in shots/, lists them in
 * shots/states.txt, writes shots/done.txt and quits. tools/run_in_ppsspp.py runs it in PPSSPP.
 */
#ifndef PCTL_SHOTS_H
#define PCTL_SHOTS_H

#include <stdint.h>

int shots_wanted(const char *dir);
void shots_tour(const char *dir, uint16_t *compose);

#endif
