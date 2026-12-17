# The link between the PSP and the PC

What PSP-Controller's PSP app and its PC app say to each other over the USB cable. The
definitions are in [`psp/common/pctl_proto.h`](../psp/common/pctl_proto.h) (the PSP's side, and
compiled into the PC app's tests) and [`src-tauri/src/proto.rs`](../src-tauri/src/proto.rs) (the
PC's side); a test checks that the two agree on every size and field offset.

## The USB device

While PSP-Controller runs, the PSP is one plain USB device:

| | |
|---|---|
| Vendor and product ID | 054C:C0C1 (PSP-Controller's own product ID; PSP-Projector's plugin is 054C:01C9, PSP-Connect's 054C:C0DE to C0E0) |
| Interface | one, vendor class (0xFF) |
| Endpoints | 0x81 bulk IN (PSP to PC), 0x02 bulk OUT (PC to PSP), 512 bytes at high speed |
| Driver on Windows | WinUSB, chosen by Windows itself: the device answers Microsoft's OS descriptor questions (string 0xEE "MSFT100", vendor code 0x43, compatible ID "WINUSB") |

The PSP's bus driver answers every string request with the driver's one string descriptor, so
the device has no product name or serial number.

## Messages

Every message is **one USB transfer**: an 8-byte header and its payload, little endian.

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | magic, 0x4350 ("PC") |
| 2 | 1 | type |
| 3 | 1 | flags (0) |
| 4 | 4 | payload length |

A transfer whose length would be a multiple of 64 bytes gets one zero byte added at its end, so
that it always ends with a short packet and the receiving side's request completes at once; the
header says how long the message really is.

### PC to PSP (endpoint 0x02)

| Type | Name | Payload | When |
|---|---|---|---|
| 0x01 | HELLO | magic "PCTL", version 1, flags, session, reserved (16 bytes) | The PC opened the PSP. The PSP forgets the session before (its picture, its sound) |
| 0x02 | STATE | state, flags, profile[40], target[40], note[80] (164 bytes; UTF-8, zero-terminated) | After HELLO_REPLY and on every change: what the PSP shows while no picture comes |
| 0x03 | FRAME | a 24-byte header, then tile records (below) | A new picture, when the one before has arrived |
| 0x04 | AUDIO | seq, rate 44100, frames, channels 2, format 1 (12 bytes), then 16-bit stereo samples | Every 10 ms of the game's sound (441 sample frames) |
| 0x05 | PING | id, pc_time_ms, 0 (12 bytes) | Once a second; it also tells the PSP the PC is there (after 3 s of silence the PSP says the PC is gone) |
| 0x06 | BYE | reason: 0 the PC app was closed, 1 PSP-Projector or PSP-Connect started on the PC | Before the PC lets go of the PSP |

STATE values: 0 stopped, 1 controls only, 2 picture, 3 no window, 4 refused. Its flags: 1 the
game's sound follows, 2 the game's window is in front (keys reach it), 4 the test picture is
sent (the PSP times the delay, below).

### PSP to PC (endpoint 0x81)

| Type | Name | Payload | When |
|---|---|---|---|
| 0x41 | HELLO_REPLY | magic, version, USB speed, PSP model, session, app version, biggest message it takes, 480, 272, pixel format, sound, takeover (28 bytes) | Answer to HELLO |
| 0x42 | INPUT | seq, psp_time_us, buttons, downs, stick x, stick y, flags, frame_shown (24 bytes) | At once on every change (the PSP reads its controls 180 times a second), else every 50 ms |
| 0x43 | STATS | pictures received and shown, bytes, pictures a second, decode and draw times, sound waiting, gaps, dropped sound, measured delay, battery, flags, receive size, errors (44 bytes) | Once a second |
| 0x44 | PONG | the PING's id and pc_time_ms, psp_time_us | Answer to PING |

INPUT carries the buttons held now (pspctrl.h's bits) and `downs`, every button that went down
since the INPUT before, so a press shorter than one message is not lost. Its flags: 1 heartbeat
(nothing changed), 2 the PSP's own menu is open (everything is let go on the PC), 4 the PSP's
picture is incomplete (the PC sends every tile in its next FRAME). Its `frame_shown` is the newest
FRAME on the PSP's screen.

The PSP's kernel module keeps the newest INPUT apart from the other messages and sends it first,
so the controls never wait behind anything; they also have the IN endpoint to themselves, while
pictures and sound go the other way.

## Pictures

The picture is the PSP's screen, 480 × 272, cut in 16 × 16 tiles: 30 across, 17 down, 510 in
all (the last row is half off the screen). A FRAME sends the tiles that changed since the one
before; a key frame (flag 1) sends all of them. The PSP applies them to the picture it has and
shows it at its next screen refresh.

Pixels are 16 bits, little endian, in the PSP's own layout (its 5650, as the graphics chip and
the screen read it): red in bits 0–4, green in 5–10, blue in 11–15. That is the reverse of the
usual RGB565: packed the usual way, orange shows as blue. The PC packs it, so the PSP copies
pictures to its screen as they come; pure red is `0x001F` on the wire, pure blue `0xF800`.

FRAME header: frame number, the newest INPUT seq the PC had handled when it took the picture,
pc_time_ms, width, height, tile count, pixel format, flags, reserved.

Each tile record starts at an even offset with a u16 tile index (row × 30 + column), a u8 kind
and a u8 `extra`:

| Kind | Name | Then | Size |
|---|---|---|---|
| 0 | FILL | u16 colour, u16 0 | 8 |
| 1 | RAW | 256 pixels, row by row | 516 |
| 2 | RLE | u16 n, then n bytes of runs, one 0 byte if n is odd | 6 + n, even |
| 3 | PAL4 | `extra` = colours (1 to 16); the colours, then 128 bytes of 4-bit indices (first pixel of each pair in the low half) | 4 + 2 × colours + 128 |
| 4 | PAL8 | `extra` = colours − 1 (1 to 256 colours); the colours, then 256 bytes of indices | 4 + 2 × colours + 256 |

A run starts with a byte `c`: below 0x80, `c + 1` pixels follow; from 0x80, `c − 0x7F` copies
(up to 128) of the one pixel that follows. The PC tries each kind for each changed tile and sends
the smallest. Pixel art has few colours per tile, so most tiles go as RLE or PAL4: a whole
16:9 pixel-art screen (a made-up one in the tests) is 39 KB as a key frame and 24 KB when it
scrolls by a pixel, against 263 KB raw.

The PC sends a picture only when the one before has arrived, so a picture never waits behind
another one: when the cable or the PSP is slower than the game, pictures are dropped, never
queued, and the one that goes is always the newest.

## Sound

The game's sound only (Windows' process loopback for the game's process and its children),
converted by Windows to 44.1 kHz, 16-bit, stereo, sent in 10 ms pieces. At most 120 ms wait on
the PC; older pieces are dropped. The PSP gathers 3 blocks of 512 sample frames (35 ms) before it
plays, and when more than 12 blocks (140 ms) are waiting it drops down to 3 again, so the delay
never grows.

## The delay from a button to the PSP's screen

With the test picture chosen on the PC, the middle of the picture is a square that is white
while Cross is held. The PSP notes the time Cross goes down and watches the middle of each
picture it decodes; when it turns bright it notes when that picture will reach the middle of
its screen (at its next screen refresh) and reports the difference in STATS. That covers the whole way: the PSP
reading its controls, the INPUT, the PC drawing, packing and sending the picture, and the PSP
decoding and showing it. A game adds its own time on top (the time it takes to react to a key
and draw, and the time until the capture sees its new picture).

## Taking turns with PSP-Projector and PSP-Connect

On the PC, PSP-Controller does not run while PSP-Projector or PSP-Connect does: it checks once a
second (their single-instance marks, else their program names) and, when one starts, tells the
PSP (STATE refused, then BYE 1), lets go of every key and of the USB connection. It sets a mark of
its own, the named mutex `PSP-Controller.SingleInstance`, for them to check in turn.

On the PSP, the kernel module waits until PSP-Projector's or PSP-Connect's plugin (if the custom
firmware loaded it with the game) has finished starting its USB function, then stops that
function and starts its own. HELLO_REPLY's `takeover` says which it stopped. The plugins
themselves are not changed; they see a disconnect and wait.
