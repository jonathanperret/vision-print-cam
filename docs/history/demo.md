# vpc-demo: history

Moved here from [its README](../../rust-sdk/demo/README.md) on 2026-12-26, as it was written. Not instructions.

## First runs

Run in `emu` first (2026-12-20), then **launched on the camera** twice on 2026-12-21
with `tools/ramlaunch.py` (builds `e58dd3bdfd83c40e` and `79fc7ee559d656f5`, and `d4e87a7e06e82b04`, started by the launcher on 2026-12-24; `build/` now holds `e9100e8c6e1c46cb`, with the way back to the launcher and a screen that stays dark until its first picture, not yet run on the camera; logs
`logs/vpc-demo-20261221-*.log`, not in Git): each time the image loaded, reported display and sound ready, and reached the menu. The
logs end there. The owner reports that it "worked great on the camera" (2026-12-21); nothing on the camera was measured.

## KEYS

Measured in the emulator (`run-emu.sh`, session `keytone`, [../shots/demo/keytone.txt](../../rust-sdk/shots/demo/keytone.txt)): the seven keys
give 118, 157, 210, 440, 740, 932 and 1312 Hz, against 111, 156, 210, 440, 740, 928 and 1312 Hz computed (counting zero crossings
is coarse at low pitch), and silence in the 0.4 s between keys. The tone starts 50 to 130 ms after the key, mostly the two 64 ms
audio blocks queued ahead.

**Not tried: two keys at once.** Nobody has measured what this camera's ladder reads with two keys down. By default the emulator gives
one value per key (the key pressed last wins); `--ladder own` and `--ladder chain` are guesses at the real thing. Predictions, and a decoder for
several keys: [`re/keys/README.md`](../../re/keys/README.md). On the camera the tone will follow whatever the resistors produce.

## Measured in the emulator

From [../shots/demo/tour.log](../../rust-sdk/shots/demo/tour.log) and the INFO screen. Times are the emulator's model of the CPU, which follows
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
display path), the frame rate, the key feel. The emulator's WAV was measured (levels over time, [tour-sound.png](../../rust-sdk/shots/demo/tour-sound.png)),
not listened to.

## Where `rust-sdk/demo/README.md` spoke of the C SDK

The lines as they were until 2026-12-26:

- | `keys` | `Key` named as on the camera, events from the SDK's queue, held state, the ladder value |
- | `sound` | Four voices (square, pulse, triangle, saw, noise) with slides and fades, melodies; 16 kHz, two 64 ms blocks in flight on the SDK's gapless stream |
- | `console`, `println!` | picolibc's stdout: USB log ring and UART |
- | `heap` | Global allocator over picolibc `malloc`/`memalign` with usage counters |
