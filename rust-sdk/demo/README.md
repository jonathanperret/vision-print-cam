# vpc-demo: a larger Rust program for the camera

Five screens behind a menu, with sound, written in Rust with [../apx](../apx). Run in `emu` first (2026-12-20), then **launched on the camera** twice on 2026-12-21
with `tools/ramlaunch.py` (builds `e58dd3bdfd83c40e` and `79fc7ee559d656f5`, and `d4e87a7e06e82b04`, started by the launcher on 2026-12-24; `build/` now holds `e9100e8c6e1c46cb`, with the way back to the launcher and a screen that stays dark until its first picture, not yet run on the camera; logs
`logs/vpc-demo-20261221-*.log`, not in Git): each time the image loaded, reported display and sound ready, and reached the menu. The
logs end there. The owner reports that it "worked great on the camera" (2026-12-21); nothing on the camera was measured.

| Screen | What it does | Keys |
|---|---|---|
| Menu | Moving background, the five entries, a description of the selected one | UP/DOWN pick, SHUTTER or M open |
| FIRE | Heat cells (160 x 120) rise, drift and cool, drawn 2 x 2 through a 64-colour ramp; three colour sets; crackle | SHUTTER source, UP/DOWN wind, M colours |
| SPACE | Cube, octahedron or icosahedron turning on three axes over 240 stars, integer 3D, edges sorted far to near | SHUTTER solid, UP/DOWN speed, M stop turning |
| ROCKS | A small game: steer the ship, shoot, big rocks split, three ships, faster every 250 points; sound effects | UP/DOWN steer, SHUTTER (held) fire |
| KEYS | The seven keys where they sit on the camera, lit while held, with counts; the ladder value against the stock centres; the last events; a continuous tone whose pitch is the ladder value itself | any; BACK held 1 s leaves |
| INFO | Build, uptime, heap, memory layout, display, sound and UART counters, frame time per screen against 33 ms | PRINT held 2 s panics on purpose |

Everywhere: BACK returns to the menu, POWER held 2 s ends the demo (a progress bar from 0.3 s; the screen goes dark at 2 s): back to the card launcher if it started the demo, or else the camera switches off, once the key is let go. Nothing touches the flash, the
memory card, the image sensors or the printer; no pin is driven by this program, nor by `apx` with the features it uses.

![menu](../shots/demo/menu.png) ![fire](../shots/demo/fire.png)
![space](../shots/demo/space-ico.png) ![rocks](../shots/demo/rocks-play2.png)
![keys](../shots/demo/keys.png) ![info](../shots/demo/info.png)

## How it is built

`cargo build` here ([tools/vpc](../../tools/vpc/README.md)); `cargo run` starts it in the emulator. `./run-emu.sh` runs four scripted sessions in `emu`
(a tour of every screen with the sound saved as WAV, the panic, power-off, the KEYS tone per key) and leaves screenshots and logs in `build/emu/`.

## What `apx` gives a program

| Module | |
|---|---|
| `Board::init`, `service` | Starts UART console, USB debug link, keys, screen, speaker; `service()` polls all of them, the watchdog and the mixer |
| `display` | `Frame`: 320 x 240 palette indices, an embedded-graphics `DrawTarget`; `Palette` with gradients; `Display::present` converts to NV21 (luma per pixel, chroma averaged per 2 x 2) into two alternating plane sets and queues the DMA; frame statistics |
| `keys` | `Key` named as on the camera, events from the SDK's queue, held state, the ladder value |
| `sound` | Four voices (square, pulse, triangle, saw, noise) with slides and fades, melodies; 16 kHz, two 64 ms blocks in flight on the SDK's gapless stream |
| `console`, `println!` | picolibc's stdout: USB log ring and UART |
| `time` | 32768 Hz ticks, `Instant`, `delay_ms` that keeps serving |
| `heap` | Global allocator over picolibc `malloc`/`memalign` with usage counters |
| `mem` | Sizes of the image's regions from linker symbols |
| panic handler | Message on the console and on a red screen, then keeps the debug link alive |

## KEYS: the ladder as a pitch

While the ladder reads anything below 990 (idle is 1023), KEYS holds a triangle tone whose pitch comes from the raw ladder value,
not from the decoded key: 0..1023 maps to four octaves from 110 Hz to 1760 Hz, 48 semitones interpolated between them. It is read
every frame and the pitch glides over one frame to the new value, so a value the key table does not know (two keys at once, a key
half pressed) gives a pitch of its own. The sound fades out over 80 ms when the ladder returns to idle. `apx::sound` gained
`hold`, `glide` and `release` for this.

Measured in the emulator (`run-emu.sh`, session `keytone`, [../shots/demo/keytone.txt](../shots/demo/keytone.txt)): the seven keys
give 118, 157, 210, 440, 740, 932 and 1312 Hz, against 111, 156, 210, 440, 740, 928 and 1312 Hz computed (counting zero crossings
is coarse at low pitch), and silence in the 0.4 s between keys. The tone starts 50 to 130 ms after the key, mostly the two 64 ms
audio blocks queued ahead.

**Not tried: two keys at once.** Nobody has measured what this camera's ladder reads with two keys down. By default the emulator gives
one value per key (the key pressed last wins); `--ladder own` and `--ladder chain` are guesses at the real thing. Predictions, and a decoder for
several keys: [`re/keys/README.md`](../../re/keys/README.md). On the camera the tone will follow whatever the resistors produce.

![KEYS with UP held: tone 156 Hz](../shots/demo/keytone-up.png) ![KEYS with PRINT held: tone 928 Hz](../shots/demo/keytone-print.png)

## Measured in the emulator

From [../shots/demo/tour.log](../shots/demo/tour.log) and the INFO screen. Times are the emulator's model of the CPU, which follows
the SDK's two clock calibration figures; they are not camera measurements.

| Screen | Frames per second | Drawing | Palette to NV21 | Waiting for the screen |
|---|---|---|---|---|
| Menu | 30 | 19.6 ms | 6.4 ms | not logged |
| FIRE | 30 | 14.6 ms | 6.4 ms | not logged |
| SPACE | 30 | 7.0–9.3 ms | 6.4 ms | not logged |
| ROCKS | 30 | 5.7–6.2 ms | 6.4 ms | 0.1 ms |
| KEYS | 30 | 14.3 ms | 6.4 ms | 0.3 ms |
| INFO | 30 | 17.1 ms | 6.4 ms | 0.2 ms |

Sound: 595 blocks of 64 ms queued in 40 s, no underrun. Heap: 128 bytes in use at the menu after every screen, peak 19,408 bytes
(the fire's cells). Image: 220 KB loaded, of which Rust 164 KB (the program 79 KB, `apx` 29 KB, embedded-graphics 28 KB, `core`
20 KB, compiler_builtins 5 KB, `alloc` 3 KB); 501 KiB of the 768 KiB bank in use with the frame, plane and audio buffers. The Rust
half of the final ELF is 34,039 instructions, all from the base set, each of its 4,582 branches followed by `l.nop`.

## Not verified

Not measured on the camera (the owner's report above is the only record beyond reaching the menu): the speaker level, the colours (the panel's inversion was handled for DOOM; this program uses the same
display path), the frame rate, the key feel. The emulator's WAV was measured (levels over time, [tour-sound.png](../shots/demo/tour-sound.png)),
not listened to.
