# PSP-Controller

Play a PC game with the PSP in your hands. PSP-Controller is two programs: an app on the PSP
that reads its buttons, D-pad and stick, and an app for Windows, Linux and macOS that turns them
into key presses, mouse moves or a virtual Xbox controller for the game, from a profile. The game's picture and
its sound go the other way, to the PSP's screen and speakers, over the same USB cable: the PC
game plays on the PSP. It works with any game: one played with the keyboard, the mouse or a
gamepad, in a window you choose.

Part of Raven Suite, where it is the app called **Control**.

![The window: the PSP drawn with the key each button presses, and on its screen the picture the PSP shows](docs/screenshots/playing.png)

| File | Runs on |
|---|---|
| `PSP-Controller.exe` | Windows 10 (2004 or newer) / 11, 64-bit. One file, nothing to install. It needs WebView2, which is part of Windows 11 and of an up-to-date Windows 10. For games that read only a gamepad: the ViGEmBus driver (see [Gamepad](#gamepad)) |
| `PSP-Controller-linux-x86_64.AppImage` | 64-bit Linux, X11 or Wayland: Ubuntu 22.04 or newer, Fedora, Debian 12, Mint and the like (see [Linux](#linux)) |
| `PSP-Controller-macos.zip` | macOS 13 or newer, Apple silicon and Intel; no virtual controller there (see [macOS](#macos)) |
| `PSPController` folder: `EBOOT.PBP` and `pctlusb.prx` | A PSP with custom firmware: ARK-4, or PRO / ME / LME (made for the PSP-3000 and tried on one) |

What follows is written for Windows, where PSP-Controller was made and is tried with a PSP. On
Linux and macOS it is used the same way; what differs there, and what is tried, is under
[Linux and macOS](#linux-and-macos).

## Using it

1. Copy the `PSPController` folder to the PSP's memory stick, into `PSP/GAME`
   (`ms0:/PSP/GAME/PSPController/EBOOT.PBP`, and `pctlusb.prx` beside it). To remove it, delete
   the folder. `PSP-Controller.exe` can do this for you: with it open, turn on USB mode on the
   PSP and press **Copy to the PSP**. From then on it keeps the PSP's copy up to date: when the
   PSP is in USB mode with an older PSP-Controller on it, the new one is copied over by itself
   (and while connected, the window says when the PSP's is older).
2. Start **PSP-Controller** on the PSP and connect it to the PC with a USB cable.
3. Start `PSP-Controller.exe`. It finds the PSP by itself. The first time, Windows gives the PSP
   its driver by itself (WinUSB, built into Windows); if it does not, the window offers **Set up
   the driver** (Windows asks for administrator rights once).
4. Start the game and choose its window under **Picture**: any window, the game's, an
   emulator's. Choose the **profile** that fits the game (see below), or make one of your own.
   PSP-Controller remembers the profile you play each game with: choosing that game's window
   again picks its profile by itself.
5. Press **Start playing**. The game's window comes to the front, its picture and sound go to the
   PSP, and the PSP's buttons press the profile's keys.

Keys go only to the game's window, and only while it is in front (switch **Keys only to the
game** off to send them wherever the keyboard is). They never go into PSP-Controller's own
window. **Stop**, closing the window, a profile change, the PSP's menu and a pulled cable all let
go of every key that is held, and put the virtual controller at rest.

**Full screen.** Play the game in a window or borderless (often called "full-screen window" or
"borderless window" in its options). A game in *exclusive* full screen may give a black or
frozen picture as a window, and Windows minimizes it as soon as another window comes up. For a
game that has neither a window nor borderless mode, choose **The whole screen** under Picture:
the main screen is sent as it is, whatever is on it.

### On the PSP

![The PSP showing the game's picture](docs/screenshots/psp/11-picture.png)

The PSP's screen says what is going on: waiting for the PC, which profile and window the PC uses,
that the PC stopped, that no window is chosen, or the game's picture.

- **SELECT + START** opens PSP-Controller's menu (the buttons go to the menu, not the game, and
  every key is let go on the PC). It shows the connection, pictures a second, the delay, the
  sound and the battery, and offers **Turn the screen off** (to save battery while you watch the
  PC's monitor; the screen stays off while you play, and SELECT + START, the screen button or
  HOME light it again), **Show the frame rate** in a corner, and **Quit PSP-Controller**.
- **HOME** quits, as in any PSP app.
- SELECT alone is a button of the game's (see the profiles below).

![PSP-Controller's menu on the PSP](docs/screenshots/psp/13-menu.png)

### Profiles

A profile says what each PSP button presses (a key, a mouse button, the mouse wheel or a button
of the virtual Xbox controller), what the stick does (four keys, the mouse pointer, the
controller's left or right stick, or nothing, and something else while SELECT is held), and
whether the picture and the sound go to the PSP. Five come with the app as starting points;
change anything by clicking it in the window and pressing the key (or choosing a mouse button,
the wheel, a controller button or nothing). A built-in profile you changed can be put back as it
came; **New profile** makes a copy of the one in use, for a game of your own.

| Profile | For |
|---|---|
| **Keyboard: arrow keys** (the first one chosen) | Retro games, RPG Maker games, menus: arrows, Z X C V, Shift, Space, Enter, Esc |
| **Keyboard: WASD** | PC games played with the keyboard: W A S D, Space, Esc, Shift, Tab, Q, E |
| **Gamepad: Xbox controller** | Games that read only a gamepad: a virtual Xbox 360 controller |
| **Mouse** | Games and menus played with the mouse: the stick moves the pointer, buttons click |
| **Mouse and WASD: 3D games** | 3D games played with the mouse and the keyboard, such as Minecraft: the stick looks around, the D-pad walks, R and L click |

| PSP | Keyboard: arrow keys | Keyboard: WASD | Gamepad | Mouse | Mouse and WASD |
|---|---|---|---|---|---|
| D-pad | ↑ ↓ ← → | W S A D | D-pad | ↑ ↓ ← → | W S A D |
| Stick | ↑ ↓ ← → | W S A D | Left stick; with SELECT held, the right stick | The pointer | The view (the mouse) |
| Cross | Z | Space | A | Left click | Space |
| Circle | X | Esc | B | Right click | Shift |
| Square | C | Shift | X | Space | E |
| Triangle | V | Tab | Y | Enter | Wheel down |
| L / R | Shift / Space | Q / E | LB / RB | Wheel up / down | Right click / left click |
| START | Enter | Esc | Start | Esc | Esc |
| SELECT | Esc | M | Back | Tab | Tab |
| SELECT + L / R | Q / W | R / F | LT / RT | | Wheel up / down |
| SELECT + Square / Triangle | | | Left / right stick click | | |
| SELECT + D-pad ↑ ↓ ← → | | | | | F, Q, R, middle click |

SELECT is a button of its own when tapped, and its key is held while SELECT is held alone (after
0.4 s). Held with another button, SELECT makes that button press a second key: a profile can give
the PSP's eight buttons more than eight keys. When the stick does something else with SELECT held
(the gamepad's right stick), SELECT counts only when tapped. Everything is held for at least
34 ms, so a game that looks once a frame sees even the shortest tap.

**Each game keeps its profile.** The profile in use when a game's window is chosen, or chosen
while it is, is remembered for that game's program (by its folder too, so RPG Maker games, whose
program is always `Game.exe`, are told apart). Under the profile, **Picked for** lists the games
it is remembered for; × forgets one.

### Gamepad

Many PC games read only a gamepad, not the keyboard. For them the **Gamepad** profile (or any
profile with a controller button in it) plugs a virtual Xbox 360 controller into Windows while
you play, and unplugs it when you stop or choose another profile. Games see it like a real one
(XInput, DirectInput, Steam). The PSP's buttons sit where the controller's do: Cross is A,
Circle B, Square X, Triangle Y. The stick is the left stick, past a small dead zone; with SELECT
held it is the right stick. L and R are the bumpers, SELECT + L and SELECT + R pull the triggers
all the way, SELECT + Square and SELECT + Triangle click the sticks. Any button can also push the
right stick one way, for games that need it often.

The controller is made by **ViGEmBus**, a driver that is not part of PSP-Controller. Windows has
nothing built in that a desktop app can use for this (its own gamepad injection is only for
packaged Store apps with a restricted permission). ViGEmBus's author stopped working on it in
2023, but its last version, 1.22.0, works on Windows 10 and 11, and many PCs have it already from
DS4Windows and similar tools. When a profile wants the controller and ViGEmBus is missing, the
window says so, with a button: **Install ViGEmBus** downloads ViGEmBus 1.22.0's setup from its
maker (<https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0>) into
`%LOCALAPPDATA%\PSP-Controller\setup`, checks that it is exactly that file (its SHA-256), and runs
it without its wizard once you say yes to Windows. PSP-Controller finds the driver a few
seconds later; the PSP says so too. Should the setup fail, the window also offers ViGEmBus's page.

![The Gamepad profile: the buttons as the controller's, and the window saying ViGEmBus is missing](docs/screenshots/gamepad.png)

### Mouse

With the stick on **Mouse**, it moves the pointer: past a small dead zone, slowly when pushed a
little and at the profile's speed when pushed all the way. **Acceleration** sets how much finer
the small pushes are. Buttons can be the left, right and middle clicks, and the wheel (one notch
when pressed, then on while held).

**Mouse and WASD** is the mouse for 3D games, where it turns the view: the stick looks around
and the D-pad walks, as the mouse and W A S D do, with the left click on R and the right click
on L. Its keys are the ones such games mostly take (in Minecraft: Space jumps, Shift sneaks, E
is the inventory, the wheel changes the item in hand, Q drops it, F swaps hands, the middle
click picks a block); change any that a game has elsewhere. The stick is faster than the
**Mouse** profile's, with finer small pushes and a wider dead zone, so that a stick resting a
little off its middle does not turn the view. How far a push turns also depends on the game's
mouse sensitivity: set **Pointer speed** or the game's own setting to taste. The stick and the
D-pad are both under the left thumb, so walking and turning take turns.

### The picture's scaling

A game's picture is made smaller to fit the PSP's 480 × 272. A pixel-art game drawn at 640 × 360
is made smaller by three quarters; no exact pixel-for-pixel scale fits, so each PSP pixel is the
exact average of the part of the game's picture it covers (an *area* filter). Flat colours and
outlines stay as they are and every one-pixel line keeps its place; only where a game pixel falls
across two PSP pixels does an edge get a blend. This is the sharpest such a scale can be without
dropping pixels. The other choice, **Blocky (nearest)**, keeps hard edges but drops rows and
columns of the game's picture, so thin lines and the letters in text boxes come and go as the
picture moves. A picture of about 16:9 fills the PSP's screen; other shapes keep theirs, with
bars.

**Downscaling** (Raven Suite Pro) is for games drawn at 1920 × 1080 or 1280 × 720, whose
lettering the PSP's screen shows four or nearly three times smaller: strokes of two or three
pixels each cover part of a PSP pixel, and the area filter averages them with the background
into faint grey. Downscaling gives lettering, outlines and the edges of text boxes their
contrast back. Flat colours stay exactly as they are, and soft gradients and faint texture are
left alone, so a 3D scene does not turn grainy. On dialogue boxes (white lettering on dark blue
and dark on parchment, from 1920 × 1080 and 1280 × 720) the lettering's contrast rises by about
a quarter. The price is a light fringe, a pixel wide, along dark lettering on a light box.

Downscaling is part of Raven Suite Pro, the thank-you for people who support the project, and
comes in PSP-Controller's Pro version: supporters switch Pro on in Raven Suite, the app that
installs PSP-Controller, and Raven Suite installs the Pro version in this one's place. Its source is in
[`pro/`](pro/README.md), under the same licence as the rest of this repository. A
profile can keep Downscaling chosen without it: the picture then uses Sharp (area), and the
window says why.

## How it works

```
 PSP                                      USB 2.0                     PC
 ─────────────────────────────            ───────                     ─────────────────────────────────────
 controls, 180 times a second ──INPUT────────────────────────────────► mapping ──► SendInput ──► the game
 (on every change, else 50 ms)                                         (profile)  └─► ViGEmBus ───┤
                                                                                (virtual pad)       │
                                                                                                    ▼
 screen ◄── GE copy ◄── decode ◄──FRAME──── pack the changed tiles ◄── scale to 480×272 ◄── Windows Graphics
 (double buffered, at its refresh)        (the newest picture only)    (area filter)        Capture (its window)
 speakers ◄── sound ring ◄───────AUDIO──── 10 ms pieces ◄── process loopback (the game's sound only)
```

- **The PSP app** (`psp/app`, C, PSPSDK) reads the controls 180 times a second on a thread of its
  own and sends them at once when they change (else every 50 ms), and the PSP's kernel module
  sends the newest controls before anything else. Pictures are decoded on another thread into a
  picture in memory and copied to the screen by the GE, double-buffered, at the screen's refresh:
  no tearing, and reading the controls never waits for drawing. The sound plays from a ring that
  starts after 35 ms and drops back to 35 ms when more than 140 ms pile up.
- **The PSP's kernel module** (`psp/kmod`, `pctlusb.prx`) is PSP-Controller's USB device: one
  interface, a bulk endpoint each way, its own product ID (054C:C0C1), and Microsoft's OS
  descriptors so that Windows binds its built-in WinUSB driver by itself. The app loads it with
  the custom firmware's KUBridge.
- **The PC app** (`src-tauri`, Rust, Tauri 2; the window in `src`, Svelte 5) talks to the PSP
  through WinUSB with the `nusb` library. Controls become keys on the thread that reads them
  (key presses as scan codes, which games read; the mouse through SendInput; the virtual
  controller's state through ViGEmBus, with the `vigem-client` library). The game's window is captured with Windows
  Graphics Capture (only the inside of the window, no border, no mouse pointer), scaled into the
  PSP's own 16-bit colours (red in the low bits, as the PSP's screen reads them), packed as the
  tiles that changed (fill, run-length or small-palette, whichever is smallest), and sent
  when the PSP has taken the picture before: pictures are dropped, never queued. The sound is the
  game's process alone (WASAPI process loopback), so other programs' sounds stay on the PC.
- The protocol is in [docs/protocol.md](docs/protocol.md).

### How fast

Measured on the PC (a made-up pixel-art picture in the tests, 1920 × 1080): scaling to 480 × 272
takes 4.7 ms, packing 0.4 ms; a whole new picture is 39 KB, a picture that scrolled by a pixel
24 KB (raw it would be 263 KB). At 60 pictures a second that is 1.5 to 2.5 MB/s over a cable that
carries far more.

The window shows, while playing: pictures a second taken, sent and shown on the PSP, their size,
the time each step takes, the sound waiting on the PSP, the USB round trip, and the delay from a
button to the PSP's screen. For that delay choose **Test picture** under Picture and hold Cross:
the square in the middle turns white on the PSP, which times how long that took (from its own
button reading to the picture on its own screen; [details](docs/protocol.md#the-delay-from-a-button-to-the-psps-screen)).
A game adds its own time to react and draw (typically one to three frames) and the capture's
(up to a frame).

**On a PSP-3000** with the test picture: 59 pictures a second shown on the PSP, and 25 ms from a
button to the PSP's screen. With a game played on it, about 30 pictures a second reached the
PSP: each picture is sent only once the one before has arrived, so a picture that
takes a little longer than a frame to capture, pack and send costs the next one. Sending the next
picture while the PSP still decodes the last is a possible later improvement.

## Taking turns with PSP-Projector and PSP-Connect

PSP-Controller, PSP-Projector and PSP-Connect all use the PSP's USB connection, so only one of
them can run at a time.

- **On the PC**, PSP-Controller will not run while PSP-Projector or PSP-Connect does: it says
  which one to close, and if one is started while PSP-Controller runs, it tells the PSP, lets go
  of every key and lets go of the USB connection at once. It looks for their single-instance
  marks and their programs once a second, and sets a mark of its own
  (`PSP-Controller.SingleInstance`) that they can look for. On Linux and macOS the mark is a
  lock file: each app holds a lock on `PSP-Controller.lock`, `PSP-Projector.lock` or
  `PSP-Connect.lock` while it runs, in `$XDG_RUNTIME_DIR/raven-suite/` on Linux and
  `$TMPDIR/raven-suite/` on macOS (`/tmp/raven-suite-<uid>/` where neither is set).
- **On the PSP** it works whether their plugins are loaded or not, without changing them: if the
  custom firmware loaded PSP-Projector's or PSP-Connect's plugin, PSP-Controller waits until that
  plugin has finished starting, stops its USB function and starts its own. The plugins see a
  disconnect and wait. Leaving PSP-Controller (HOME, Quit) brings the PSP back to the home screen
  as usual.

## Limits

- **Games run as administrator** do not take key presses from a program that is not (Windows
  keeps them apart). Start PSP-Controller as administrator too for such a game; the window says
  when it finds one.
- **Anti-cheat** in some online games refuses key presses that a program makes, and some refuse
  virtual controllers.
- **Exclusive full screen**: see [Full screen](#using-it). Play in a window or borderless, or
  choose the whole screen.
- The picture is 480 × 272 at most 60 a second; a game of another shape gets black bars, a game
  of about 16:9 fills the screen.
- **The virtual controller** needs ViGEmBus (see [Gamepad](#gamepad)); without it, gamepad
  profiles press nothing and the window says how to get it. It is an Xbox 360 controller: games
  that want a PlayStation controller's buttons show Xbox ones. It has no rumble.
- Settings are kept in `%APPDATA%\PSP-Controller\settings.json` (on Linux
  `~/.config/PSP-Controller`, on macOS `~/Library/Application Support/PSP-Controller`).
- A log of what happened is kept in `%LOCALAPPDATA%\PSP-Controller\log.txt` (on Linux
  `~/.local/share/PSP-Controller`, on macOS `~/Library/Application Support/PSP-Controller`; up to 1 MB, then
  `log.1.txt` takes the older part): the PSP coming and going, the other apps, profile changes,
  the game's window, the picture and the sound starting or failing, where the keys go, the
  virtual controller plugged in and out, errors, and the rates once a minute. Of the PC it holds only the title of the game's own window: no
  other windows, no key presses. When something goes wrong, it says what.

## Building

```sh
npm install
npm run check && npm test          # the window: types, tests
(cd src-tauri && cargo test)       # the core: protocol, codec, scaling, mapping, the engine with a pretend PSP
npm run tauri dev                  # the app with live reload; `npm run dev` alone previews the window in a browser
npm run exe                        # out/PSP-Controller.exe
npm run bundle                     # out/PSP-Controller-linux-x86_64.AppImage on Linux, out/PSP-Controller-macos.zip on a Mac
npm run e2e                        # the built program with its pretend PSP, through WebView2's debugging port
npm run shots                      # retake the README's pictures of the window (browser preview with sample data)

# The PSP app and its kernel module, in Docker (Git Bash, Docker running):
P="$(pwd -W)"; MSYS_NO_PATHCONV=1 docker run --rm -v "$P:/src:ro" -v "$P/out/psp:/out" pspdev/pspdev sh /src/tools/build-psp.sh
# -> out/psp/PSPController/EBOOT.PBP and pctlusb.prx. Build them before the program: it carries
#    them, to keep the copy on the memory stick up to date (src-tauri/src/psp_app.rs). Without
#    them it is still built, and copies nothing.

# The macOS code, type-checked on a PC that has no C compiler for a Mac (once: rustup target add
# aarch64-apple-darwin). PSP_CONTROLLER_CHECK_ONLY leaves the PSP's C out of it (build.rs), and
# DOCS_RS keeps objc2 from building its own bit of Objective-C. It checks types, nothing more:
(cd src-tauri && DOCS_RS=1 PSP_CONTROLLER_CHECK_ONLY=1 cargo check --target aarch64-apple-darwin --tests)

# The PSP app's screens in PPSSPP (a tour with made-up states; pictures in out/ppsspp_shots,
# PPSSPP's own pictures of its screen, compared with them, in out/ppsspp_shots/screen):
python -I tools/run_in_ppsspp.py --ppsspp <folder of PPSSPPWindows64.exe>
```

`PSP-Controller.exe --demo` runs the app with a pretend PSP: it takes the PC's messages as the
PSP does (decoding every picture with the PSP's own decoder, compiled for the PC), and its buttons
can be pressed on the drawing in the window. In the demo the keys are only written down in the
window, never pressed.

`tools/make_icon.py` draws the app's icon (its tile in the hub: `#f472b6`, a gamepad);
`tools/make_psp_assets.py` makes the PSP app's fonts and its pictures in the PSP's menu.

### Tests

- **The core** (`cargo test`): the protocol against the C header (sizes and every field offset);
  every kind of tile through the PSP's own decoder; frames always readable by the PSP and never a
  multiple of 64 bytes long; the colours against the PSP's own layout (pure red is `0x001F` on
  the wire, pure blue `0xF800`; the test picture's colours as the PSP reads them) and the sound's
  channel order; scaling (exact averages, flat colours stay exact, 16:9 fills the screen, other
  shapes get bars); the mapping (presses, releases, held keys, the shortest press, SELECT taps,
  holds and combinations, the stick's dead zone without chatter, the mouse's dead zone, speed
  and acceleration, the wheel, walking, looking and clicking at once with the 3D games' profile,
  the gamepad's buttons, triggers and both sticks, SELECT + stick,
  profile changes and the PSP's menu letting go of everything and putting the controller at
  rest); the controller's buttons against XInput's; the PSP app's button filter and its sound ring (C,
  compiled for the PC); settings (games remembered with their profiles, and a file of the first
  version naming profiles that are gone falling back to the default); the log; the engine from
  end to end with the pretend PSP, and the virtual controller plugged in only while playing with
  a profile that uses it (through a stand-in: no controller is made on the PC); and
  that the app cannot hang the way it once did: the real window listing runs on the engine's
  thread while another thread, owning a window, hammers the engine with the window's commands.
  Keys go to a recorder, never to the desktop; the virtual controller to a stand-in.
- `cargo test -- --ignored` also captures a window the test opens itself (see-through and
  click-through, so nothing shows) and takes the sound of the test's own process.
- **The Linux and macOS parts** have tests in the core too: every key's evdev code and Mac key
  code, the udev rules against the USB product IDs, the mount table, the lock files, PipeWire's
  messages, the mixing of several sound streams, and the change from macOS's 48 kHz to the
  PSP's 44.1 kHz. On Linux four more tests work with the real system and run only where it has
  what they need (`cargo test -- --ignored <name>`):
  - `the_devices_send_what_they_are_told` (needs `/dev/uinput`): makes the keyboard-and-mouse
    device and the controller for real, and reads back from the kernel what they sent: every
    key the window offers, mouse buttons and moves, the wheel, the controller's buttons, a
    trigger, both sticks and the D-pad, and that the controller is gone once unplugged.
  - `a_window_on_the_x11_screen_is_listed_fronted_and_captured` (needs an X11 screen with a
    window manager; `xvfb-run` with `openbox` will do): another program's window is listed with
    its title, program and size, PSP-Controller's own windows are not, it is brought to the
    front and seen there, its picture is compared pixel for pixel with what was drawn, also
    while another window covers it, the whole screen is taken, and a closed window leaves the
    list and ends its capture.
  - `the_games_own_sound_is_taken_and_no_other_programs` (needs a sound server and sox's
    `play`): two programs play a tone each; the game's sound holds its own tone and none of
    the other's, "everything" holds both, and a program that plays nothing gets everything
    after two seconds, with the note that says so.
  - `what_is_picked_in_the_desktops_dialog_is_captured` (needs a Wayland session with the
    ScreenCast portal; sway with xdg-desktop-portal-wlr and `chooser_type=none` picks the
    screen by itself, and sends a picture whenever the screen is drawn anew, so something has
    to change on it): pictures of the screen's size arrive, in the screen's colour when
    `PSP_CONTROLLER_TEST_COLOUR` names it (`336699`), and stopping and starting does not ask
    again.
- **The window** (`npm test`): names, numbers, pixels (in the PSP's colour layout).
- **The built program** (`npm run e2e`): connects to the pretend PSP, shows the test picture on
  it with its colours the right way round, presses Cross and sees Z go down and the PSP's
  square turn white, SELECT + L, changing a key and putting the profile back, changing profiles
  while playing (the gamepad's A and its rest, the mouse wheel, the 3D games' left click), Stop,
  and the log of it all.
- **The PSP app** in PPSSPP: every screen, the menu, and a picture decoded and drawn by the PSP
  app itself (compared pixel for pixel). Each screen is also compared with PPSSPP's own picture
  of its window, which reads the PSP's pixels as the PSP does: colours the wrong way round fail.

**Tried on a PSP-3000:** the USB link, Windows binding WinUSB by itself, the takeover, the test
picture at 59 pictures a second with 25 ms from a button to the screen, a keyboard game played
from the PSP with its picture and sound, the colours, and changing profiles while playing. The
gamepad and mouse profiles, and games remembered with their profiles, are not tried on the PSP
yet; the virtual controller is not tried with ViGEmBus installed (only through a stand-in).
Install ViGEmBus is tried as far as the download and its checksum (`cargo test -- --ignored`); its
run of the setup is not tried yet.

## Linux and macOS

The PSP's side is the same for all three systems. In the PC app the parts that differ are kept
apart, one per system behind the same calls:

| Part | Windows | Linux | macOS |
|---|---|---|---|
| Keys, mouse (`src-tauri/src/input`) | SendInput, scan codes | uinput (`/dev/uinput`): a keyboard and mouse made by the kernel, the same on X11 and Wayland | CGEvent; needs the Accessibility permission |
| Virtual controller (`src-tauri/src/input`) | ViGEmBus, if installed | uinput: a second device that says it is a wired Xbox 360 controller (045E:028E) | None: it needs a driver that Apple has to approve |
| Picture (`src-tauri/src/capture`) | Windows Graphics Capture | Windows of X11 programs, also in a Wayland session (XWayland): the window manager's list, XComposite and XShm. Anything else in a Wayland session: the ScreenCast portal (PipeWire), picked in the desktop's dialog | ScreenCaptureKit; needs the Screen Recording permission |
| Sound (`src-tauri/src/sound`) | Process loopback | The sound server's PulseAudio side (PipeWire's or PulseAudio itself): the game's own streams, else everything the computer plays | ScreenCaptureKit: the game's program alone |
| USB (`src-tauri/src/usb.rs`) | WinUSB through `nusb` | `nusb` (usbfs); a udev rule | `nusb` (IOKit); no driver needed |
| What the system must allow (`src-tauri/src/access.rs`) | Nothing but the PSP's driver (`driver.rs`) | One udev rules file, for the PSP and `/dev/uinput` | Accessibility, Screen Recording |
| The other apps (`src-tauri/src/exclusive.rs`) | Named mutexes, the process list | Lock files | Lock files |
| The memory stick (`src-tauri/src/psp_app.rs`) | Drive letters | What is mounted under `/media`, `/run/media` and `/mnt` | Volumes in `/Volumes` |

**Tried**, on Ubuntu 22.04 in Docker with the pretend PSP, without a desktop of its own:

- the core's tests, and the four that work with the real system (see [Tests](#tests)): the
  uinput devices read back from the kernel; a window on an X11 screen (Xvfb with openbox)
  listed, fronted and captured; the game's own sound and everything, with PipeWire 0.3.48's
  PulseAudio side and with PulseAudio 15.99; the desktop's dialog with sway 1.7 and
  xdg-desktop-portal-wlr, which picks the screen by itself;
- the AppImage, started with the pretend PSP on an X11 screen and on sway with no X11 at all:
  the window, the test picture played at 60 pictures a second, a button pressed;
- **Allow it**, which put the rules file in place through pkexec, word for word.

**Not tried yet** on Linux: a real PSP (the USB link, and the rules letting an ordinary user
open it and `/dev/uinput`), a game played, keys and the controller as a game or Steam sees
them, GNOME's and KDE's own dialogs, and systems other than Ubuntu 22.04.

**macOS** cannot be built or run where PSP-Controller is made: there its code is only
type-checked, for both kinds of Mac (see [Building](#building)). GitHub's Mac builds it, runs
the core's tests and starts the app once with the pretend PSP
(`.github/workflows/release.yml`). Nothing else is tried there: no key pressed, no picture or
sound taken, no permission asked for, no PSP connected.

### Linux

`PSP-Controller-linux-x86_64.AppImage` is for 64-bit (x86_64) Linux on X11 or Wayland: Ubuntu
22.04 or newer, Fedora, Debian 12, Mint and the like. One file, nothing to install.

1. Make the AppImage a program and start it:
   `chmod +x PSP-Controller-linux-x86_64.AppImage && ./PSP-Controller-linux-x86_64.AppImage`
   (or **Properties → Allow executing file as program** in the file manager, then double-click).
   An AppImage needs FUSE 2: if it does not start, install it (`sudo apt install libfuse2` on
   Ubuntu 22.04, `libfuse2t64` on 24.04), or start it with `--appimage-extract-and-run`.
2. Linux lets only the administrator talk to the PSP over USB and make input devices. The
   window says so and offers **Allow it**: the system asks for the administrator's password
   once (pkexec), and PSP-Controller puts one file in place,
   `/etc/udev/rules.d/70-raven-suite-psp.rules`, has udev read it, loads the kernel's uinput
   module and applies the rules to the devices that are there. PSP-Projector and PSP-Connect
   use the same file. It allows both for the person sitting at the computer (udev's `uaccess`,
   which systemd-logind or elogind acts on), not for everyone:

   ```
   # Raven Suite: lets the person at this computer use a PSP over USB (PSP-Projector, PSP-Connect,
   # PSP-Controller), and lets PSP-Controller make its virtual keyboard, mouse and controller.
   SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="01c9", TAG+="uaccess"
   SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0de", TAG+="uaccess"
   SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0df", TAG+="uaccess"
   SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0e0", TAG+="uaccess"
   SUBSYSTEM=="usb", ATTR{idVendor}=="054c", ATTR{idProduct}=="c0c1", TAG+="uaccess"
   KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
   ```

   On a system without pkexec, put that file there as the administrator and run
   `udevadm control --reload-rules && udevadm trigger`.
3. From here it is used as on Windows: start PSP-Controller on the PSP, connect the cable,
   choose the game's window and the profile, press **Start playing**.

**Keys, mouse and controller.** The kernel makes a keyboard and mouse out of what PSP-Controller
writes to `/dev/uinput`, and X11, Wayland desktops and games read it as one that was plugged
in. For a profile with controller buttons a second device is there while you play: it says it
is a wired Xbox 360 controller, with the buttons and axes Linux's own driver for one has. No
driver has to be installed.

**The picture.** On X11 any window can be chosen: PSP-Controller lists them, takes the chosen
one's picture from the X server (also while another window covers it), knows whether it is in
front and brings it there. In a Wayland session this still holds for the windows of X11
programs, which most games are (through XWayland: Steam, Proton and Wine games, emulators).
Wayland shows no program another program's windows, so for anything else choose **A window or
screen, picked in the desktop's dialog**: when you start playing, the desktop asks what to
show (it needs xdg-desktop-portal with the desktop's own part, and PipeWire). What is picked
stays picked until another source is chosen. PSP-Controller cannot see which window that is,
tell whether it is in front or bring it forward: click the game yourself, and the keys go to
whichever window is in front. The window says all of this where it applies.

**The sound** is the game's own where the sound server tells its streams apart: every stream
the game's program plays, and the programs it started, is taken by itself (PipeWire with its
PulseAudio side, or PulseAudio). Where the sound server shows no stream of the game's program
within two seconds (its sound comes from another program, or a sandbox numbers programs its
own way), and for a picture picked in the desktop's dialog or the whole screen, the PSP plays
everything the computer plays; the window says which of the two it is.

It runs on X11 and on Wayland, whichever the desktop uses (GTK chooses; `GDK_BACKEND` overrides
it). WebKitGTK's DMA-BUF drawing is switched off, because it leaves the window blank on some
systems (NVIDIA's driver, virtual machines, some Wayland desktops); with NVIDIA's own driver its
compositing is switched off too. Each can be turned back on: start it with
`WEBKIT_DISABLE_DMABUF_RENDERER=0` or `WEBKIT_DISABLE_COMPOSITING_MODE=0`. The AppImage brings
WebKitGTK and GTK with it, but not the Wayland and graphics libraries or the sound server's
(libpulse, libpipewire), which have to be the system's own.

### macOS

`PSP-Controller-macos.zip` holds `PSP-Controller.app`, for macOS 13 or newer on Apple silicon
and Intel Macs (13, because the game's sound comes through ScreenCaptureKit).

1. Unzip it and move `PSP-Controller.app` to **Applications**.
2. The app is not from the App Store and is not notarized, so the first time macOS refuses to open
   it. Open it once, close the message, then go to **System Settings → Privacy & Security**, and
   by "PSP-Controller was blocked" press **Open Anyway** (and confirm). After that it opens like
   any app.
3. macOS lets an app press keys and move the mouse only with **Accessibility** switched on for
   it, and see a window and hear its sound only with **Screen Recording** (Screen & System
   Audio Recording since macOS 15). The window says which is missing and offers **Open
   Settings**, which opens that list: switch PSP-Controller on there. Screen recording counts
   once PSP-Controller is started again.
4. From here it is used as on Windows. The PSP needs no driver.

The app is signed ad hoc (it has no Apple developer certificate), and macOS ties both
permissions to the signature, which is new with each version. **After each update they have to
be given again.** If a list still shows PSP-Controller switched on from the version before,
remove it there (the − button) and let the window ask again.

There is no virtual controller on a Mac: making one needs a driver that Apple has to approve.
A profile with controller buttons says so in the window and presses nothing; the keyboard and
mouse profiles work.

## Licence

Copyright (C) 2026 Mahir Hassan. PSP-Controller is free software: you can share and change it under the GNU General Public License, version 3 or
(at your option) any later version. See [LICENSE](LICENSE).

The licence covers the code, not the Raven Suite name, the raven logo or the apps' names and
icons: see [TRADEMARKS.md](TRADEMARKS.md).

PSP-Controller's Pro version is this program with Downscaling added. Its code is not part of
this repository and not under this licence. Changes sent to this repository may also be used
in the Pro version.

Third-party parts and their licences:
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
