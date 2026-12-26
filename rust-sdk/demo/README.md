# vpc-demo: a larger Rust program for the camera

Five screens behind a menu, with sound, written in Rust with [../apx](../apx). It runs on the camera and in the emulator.

| Screen | What it does | Keys |
|---|---|---|
| Menu | Moving background, the five entries, a description of the selected one | UP/DOWN pick, SHUTTER or M open |
| FIRE | Heat cells (160 x 120) rise, drift and cool, drawn 2 x 2 through a 64-colour ramp; three colour sets; crackle | SHUTTER source, UP/DOWN wind, M colours |
| SPACE | Cube, octahedron or icosahedron turning on three axes over 240 stars, integer 3D, edges sorted far to near | SHUTTER solid, UP/DOWN speed, M stop turning |
| ROCKS | A small game: steer the ship, shoot, big rocks split, three ships, faster every 250 points; sound effects | UP/DOWN steer, SHUTTER (held) fire |
| KEYS | The seven keys where they sit on the camera, lit while held, with counts; the ladder value against the stock centres; the last events; a continuous tone whose pitch is the ladder value itself | any; BACK held 1 s leaves |
| INFO | Build, uptime, heap, memory layout, display, sound and UART counters, frame time per screen against 33 ms | PRINT held 2 s panics on purpose |

Everywhere: BACK returns to the menu, POWER held 2 s ends the demo (a progress bar from 0.3 s; then a short tune): back to the card launcher if it started the demo, or else the camera switches off, once the key is let go. Nothing touches the flash, the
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

![KEYS with UP held: tone 156 Hz](../shots/demo/keytone-up.png) ![KEYS with PRINT held: tone 928 Hz](../shots/demo/keytone-print.png)

What was tried and measured, with dates and builds: [history](../../docs/history/demo.md).
