# PSP-Controller Pro

Part of PSP-Controller Pro. Copyright (C) 2026 Mahir Hassan. Licensed under GPL-3.0-or-later,
like the rest of the repository (see LICENSE).

This folder is what the Pro version adds to PSP-Controller:

| File | What it is |
|---|---|
| `src/downscaling.rs` | Downscaling: the picture made smaller, then sharpened where it has strong edges. Part of `src-tauri/src/scale.rs`, with its tests. |
| `src/entitlement.rs` | Raven Suite Pro on this PC: reads the entitlement Raven Suite keeps and checks it. Part of `src-tauri/src/edition.rs`, with its tests. |

## Building

With this folder in the tree, the usual commands build and test the Pro version:

```sh
npm run test:core      # cargo test --features pro
npm run tauri dev      # the Pro version with live reload
npm run exe            # out/PSP-Controller.exe, the Pro version
npm run bundle         # the AppImage or the Mac app
RAVEN_BASE=1 npm run test:core   # the base version, from this tree
```

A plain `cargo build` here stops with a line that says which of the two to ask for.

The program names, the window, the settings and the release files are the same as the base
version's: Raven Suite puts one in the other's place. The Pro version shows its version as
"1.0.0 Pro".

## Releases

`.github/workflows/pro-release.yml` builds, tests, signs and publishes a tag `vX.Y.Z` as
`control-vX.Y.Z` in `ryukinouu/raven-suite-pro-releases`. It needs the secret
`RELEASES_TOKEN` and the `signing` environment, as the base workflow does.
