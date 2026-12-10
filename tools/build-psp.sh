#!/bin/sh
# Builds the PSP parts inside a fresh pspdev/pspdev container. /src is the repository
# (read-only); /out receives the folder for the memory stick (PSP/GAME/PSPController).
#
#   P="$(pwd -W)"   # Git Bash
#   MSYS_NO_PATHCONV=1 docker run --rm -v "$P:/src:ro" -v "$P/out/psp:/out" pspdev/pspdev sh /src/tools/build-psp.sh
set -e
work=$(mktemp -d)
cp -r /src/psp "$work/"
cd "$work/psp/kmod"
make
psp-size pctlusb.elf
cd "$work/psp/app"
make
psp-size PSPController.elf
mkdir -p /out/PSPController
cp EBOOT.PBP /out/PSPController/EBOOT.PBP
cp ../kmod/pctlusb.prx /out/PSPController/pctlusb.prx
ls -l /out/PSPController
