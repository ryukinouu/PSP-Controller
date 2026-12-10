# EBOOT.PBP: PSP-Controller's app on the PSP. Needs ../kmod built first (its exports make the
# calls into pctlusb.prx). tools/build-psp.sh builds both in Docker.
TARGET = PSPController
OBJS = main.o input.o link.o video.o audio.o screens.o draw.o filter.o ring.o shots.o \
       pctl_frame.o pctlusb.o kubridge.o

vpath %.c ../common

INCDIR = ../common ../kmod
CFLAGS = -O2 -G0 -Wall -Wextra -Werror -std=gnu11 -fno-strict-aliasing
ASFLAGS = $(CFLAGS)

LIBS = -lpspgu -lpsppower -lpspaudio -lpspctrl -lpspdisplay -lm

PSP_FW_VERSION = 660
BUILD_PRX = 1

EXTRA_TARGETS = EBOOT.PBP
PSP_EBOOT_TITLE = PSP-Controller
PSP_EBOOT_ICON = ../assets/ICON0.PNG
PSP_EBOOT_PIC1 = ../assets/PIC1.PNG

PSPSDK = $(shell psp-config --pspsdk-path)
include $(PSPSDK)/lib/build.mak

# The stubs for pctlusb.prx's calls, from its export list.
pctlusb.S: ../kmod/exports.exp
	psp-build-exports -s $<
