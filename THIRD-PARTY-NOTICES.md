# Third-party notices

PSP-Controller is private, all rights reserved. It contains, or is built with, the work of
others under their own licences, listed here. No code from PSP-Connect, RemoteJoyLite, PSPLink or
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
| [Tauri](https://tauri.app) and the libraries it needs | The window, WebView2 | MIT or Apache-2.0 |
| [nusb](https://crates.io/crates/nusb) | Talks to the PSP over USB | MIT or Apache-2.0 |
| [windows](https://crates.io/crates/windows) (windows-rs) | Windows' functions: key presses, capture, sound, the driver setup | MIT or Apache-2.0 |
| [vigem-client](https://crates.io/crates/vigem-client) and [winapi](https://crates.io/crates/winapi) | Talks to the ViGEmBus driver for the virtual Xbox controller (the driver itself is not part of PSP-Controller: Install ViGEmBus downloads its maker's setup, BSD-3-Clause, and runs it at the player's request) | MIT (vigem-client); MIT or Apache-2.0 (winapi) |
| [serde](https://serde.rs), [serde_json](https://crates.io/crates/serde_json) | Settings, messages to the window | MIT or Apache-2.0 |
| [Svelte](https://svelte.dev) | The window's interface | MIT |

`src-tauri/Cargo.lock` and `package-lock.json` list every library the program is built with.
Most are under the MIT or Apache-2.0 licences; a few that Tauri needs are under Unicode-3.0
(`icu_*` and others), BSD-3-Clause (`alloc-no-stdlib`), Zlib (`foldhash`, `zlib-rs`), ISC
(`libloading`) and the Mozilla Public License 2.0 (`cssparser`, `selectors`, `dtoa-short`,
`option-ext`). Those under the MPL are used unchanged; their source is on
[crates.io](https://crates.io).

The PC app compiles some of the PSP app's C files for the PC (the frame decoder, the button
filter, the sound ring, the protocol's sizes), for its pretend PSP and its tests; they are
PSP-Controller's own code.
