# Third-party notices

PSP-Controller is licensed under GPL-3.0-or-later (see [LICENSE](LICENSE)). It also contains, or is
built with, the work of others under their own licences, listed here. No code from PSP-Connect, RemoteJoyLite, PSPLink or
ARK-4 is in it; the PSP system functions it calls are declared in its own code.

## In the PSP app

| Part | What it is here | Licence |
|---|---|---|
| PSPSDK (`libpspgu`, `libpspaudio`, `libpspctrl`, `libpspdisplay`, `libpsppower`, the start-up code and the import stubs) | Linked into `EBOOT.PBP` and `pctlusb.prx` by the pspdev toolchain | BSD licence, below and in [licenses/PSPSDK.txt](licenses/PSPSDK.txt) |
| newlib (the C library and `libm`) | Linked into `EBOOT.PBP` | Several BSD-style licences: [licenses/newlib.txt](licenses/newlib.txt) |
| Atkinson Hyperlegible Next (as "ReaderSans", PSP-Journal's copy) | The PSP app's letters, drawn into its code by `tools/make_psp_assets.py` | SIL Open Font License 1.1: [psp/assets/fonts/licenses/AtkinsonNext-OFL.txt](psp/assets/fonts/licenses/AtkinsonNext-OFL.txt). © Braille Institute of America, Inc. |

PSPSDK:

```
Copyright (c) 2005  adresd
Copyright (c) 2005  Marcus R. Brown
Copyright (c) 2005  James Forshaw
Copyright (c) 2005  John Kelley
Copyright (c) 2005  Jesper Svennevid
All rights reserved.
```

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the conditions in [licenses/PSPSDK.txt](licenses/PSPSDK.txt) are met; that file
holds the full licence and its disclaimer.

## In the PC app

| Library | What it does here | Licence |
|---|---|---|
| [Tauri](https://tauri.app) and the libraries it needs | The window (WebView2 on Windows, WebKitGTK on Linux, the system's web view on macOS) | MIT or Apache-2.0 |
| [nusb](https://crates.io/crates/nusb) | Talks to the PSP over USB | MIT or Apache-2.0 |
| [windows](https://crates.io/crates/windows) (windows-rs) | Windows' functions: key presses, capture, sound, the driver setup | MIT or Apache-2.0 |
| [vigem-client](https://crates.io/crates/vigem-client) and [winapi](https://crates.io/crates/winapi) | Talks to the ViGEmBus driver for the virtual Xbox controller (the driver itself is not part of PSP-Controller: Install ViGEmBus downloads its maker's setup, BSD-3-Clause, and runs it at the player's request) | MIT (vigem-client); MIT or Apache-2.0 (winapi) |
| [x11rb](https://crates.io/crates/x11rb) | Linux: talks to the X server (the list of windows, a window's picture) | MIT or Apache-2.0 |
| [zbus](https://crates.io/crates/zbus) | Linux: asks the desktop's ScreenCast portal over D-Bus | MIT |
| [libc](https://crates.io/crates/libc) | Linux and macOS: the system's own calls (uinput, the lock files) | MIT or Apache-2.0 |
| [objc2](https://crates.io/crates/objc2) with its framework crates (`objc2-*`), [block2](https://crates.io/crates/block2) and [dispatch2](https://crates.io/crates/dispatch2) | macOS: ScreenCaptureKit and the frameworks around it, for the picture and the sound | MIT; the newer ones Zlib, Apache-2.0 or MIT |
| [serde](https://serde.rs), [serde_json](https://crates.io/crates/serde_json) | Settings, messages to the window | MIT or Apache-2.0 |
| [ed25519-dalek](https://crates.io/crates/ed25519-dalek), [curve25519-dalek](https://crates.io/crates/curve25519-dalek) and [subtle](https://crates.io/crates/subtle) | In the Pro version: checks the signature on Raven Suite Pro's entitlement (below) | BSD-3-Clause |
| [base64](https://crates.io/crates/base64), [sha2](https://crates.io/crates/sha2) | Checks the ViGEmBus setup; in the Pro version, reads Raven Suite Pro's entitlement | MIT or Apache-2.0 |
| [Svelte](https://svelte.dev) | The window's interface | MIT |

`src-tauri/Cargo.lock` and `package-lock.json` list every library the program is built with.
Most are under the MIT or Apache-2.0 licences; a few that Tauri needs are under Unicode-3.0
(`icu_*` and others), BSD-3-Clause (`alloc-no-stdlib`), Zlib (`foldhash`, `zlib-rs`), ISC
(`libloading`) and the Mozilla Public License 2.0 (`cssparser`, `selectors`, `dtoa-short`,
`option-ext`). Those under the MPL are used unchanged; their source is on
[crates.io](https://crates.io).

On Linux the program opens the system's own libpulse (PulseAudio's client library) and
libpipewire while it runs; neither is part of PSP-Controller. The AppImage carries the system
libraries that Tauri bundles for it (WebKitGTK, GTK and what they need, most of them under the
LGPL), unchanged, as Ubuntu 22.04 ships them.

The PC app compiles some of the PSP app's C files for the PC (the frame decoder, the button
filter, the sound ring, the protocol's sizes), for its pretend PSP and its tests; they are
PSP-Controller's own code.

### ed25519-dalek, curve25519-dalek and subtle

PSP-Controller's Pro version checks Raven Suite Pro's entitlement with these libraries, under this licence:

```
Copyright (c) 2017-2019 isis agora lovecruft. All rights reserved.
Copyright (c) 2016-2021 isis agora lovecruft. All rights reserved.
Copyright (c) 2016-2021 Henry de Valence. All rights reserved.
Copyright (c) 2016-2017 Isis Agora Lovecruft, Henry de Valence. All rights reserved.
Copyright (c) 2016-2024 Isis Agora Lovecruft. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

Portions of curve25519-dalek were originally derived from Adam Langley's Go ed25519
implementation, under this licence:

```
Copyright (c) 2012 The Go Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER
OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
