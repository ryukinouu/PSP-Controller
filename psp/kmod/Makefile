# pctlusb.prx: PSP-Controller's USB link (kernel module, loaded by the app).
TARGET = pctlusb
OBJS = main.o driver.o exports.o

CFLAGS = -O2 -G0 -Wall -Wextra -Werror -fno-pic -fno-strict-aliasing -std=gnu11
ASFLAGS = $(CFLAGS)

PSP_FW_VERSION = 660
BUILD_PRX = 1
PRX_EXPORTS = exports.exp

USE_KERNEL_LIBC = 1
USE_KERNEL_LIBS = 1

LIBS = -lpspusb_driver -lpspusbbus_driver -lpspdisplay_driver -lpspctrl_driver

PSPSDK = $(shell psp-config --pspsdk-path)
include $(PSPSDK)/lib/build_prx.mak
