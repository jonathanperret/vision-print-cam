# Windup Post: history

Moved here from [its README](../../rust-sdk/windup/README.md) on 2026-12-26, as it was written. Not instructions.

**Ran on the camera** on 2026-12-24, build `6dfae1ab43e104a5`, with the cameras and the printer: "it all works" (owner). The build in Git,
`7b82d74b340ad1e2`, has the same sources of its own but for the way back to the launcher; it has run in the emulator only. On the web page: `?prog=windup`.

## Measured (2026-12-24)

On the camera, the first version (`337974ec5b6b2fac`): 8.8 frames per second on the title, whose text was drawn dot by dot by embedded-graphics;
23 to 27 while driving, 26.7 paused.

In the emulator, the first version and this one: title 14.3 and 25.4 frames per second; play 27 to 29 and 34 to 37. The rules went from 4.4 to
2.7 ms a frame (32-bit products, each car looks ahead at every fourth step), drawing from 15 to 11 (letters kept as bits, tiles copied by
words). `apx`'s conversion of the picture for the screen, 14.0 ms of each frame, takes about 9.4 since 2026-12-24 (`apx/src/nv21.rs`; both figures from the emulator).
On the camera (2026-12-24, builds just before and after): 14.0 ms, then 8.5 on the title and 8.9 to 9.3 in play; title 19 and 27 to 29 frames per
second, play 29 to 31 and 35 to 40. Not all of it is the conversion: the build before also drew its title more slowly (31 ms against 21 to 23,
the same drawing code; seen twice, not explained). 

On the camera, build `6dfae1ab43e104a5`, from its log: title 24.3 frames per second; play 25.7 to 33.3 over five-second windows, mean 31, longest
frame 42 ms, rules 3.7 ms and drawing 12.8 ms a frame; no sound underrun. A sheet of 436 lines: 27,904 pulses, longest 120 units, head supply
on 9.5 s, thermistor 797 at the start, 748 at the lowest.

Fewer code cache misses, as in `../drive` (its README has the steps): 6 KB of functions in on-chip RAM, an order for the others, multiply and
divide without calls, more of the CPU's instructions. In the emulator, before and after: play on foot 34.8 to 44.9 and 37.2 to 48.0 frames per
second; at the wheel about 36 to 41 and 36 to 42, in other streets. [order-scenes](../../rust-sdk/windup/order-scenes) are the scenes it was chosen on
(`../order.sh windup`). On the camera (2026-12-24), title
screen, with the C SDK: 25.2 before, 27.7 after; with the Rust drivers, in the emulator, 27.7 and 30.6. On another camera
(2026-12-25, a build that tests itself, with 6.9 KB there): 24.7 on foot, one picture of two of the screen's, and the on-chip code intact after a
picture of the player. The build with 6 KB, `1aa5e55045c34689`: 29.4 and 29.7 on the title screen.

Memory: 1167 of the 4004 KB for the program and its heap, about 900 KB of it buffers (`../apx/apx.ld`).
