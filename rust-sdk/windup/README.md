# Windup Post

A game seen from above, for the Vision Print Camera 211646, in Rust. A clockwork postman carries parcels through a town of toys laid out on
a rug: cardboard roads, wooden blocks for houses, a ribbon for a river with rulers for bridges. They walk, or borrow any tin car they
like. Whoever makes a mess is tidied away by the robot vacuums. Name, town, figures, sounds and drawings are made up here. RAM image:
nothing is written to flash or card; the best score and the pictures are forgotten at power-off. In French ("Poste à ressort") or English:
UP or DOWN on the title.

![Title](shots/title.png) ![A street](shots/street.png) ![A vacuum](shots/vacuum.png) ![The sheet](shots/sheet.png)

**Ran on the camera** on 2026-12-24, build `6dfae1ab43e104a5`, with the cameras and the printer: "it all works" (owner). The build in Git,
`7b82d74b340ad1e2`, has the same sources of its own but for the way back to the launcher; it has run in the emulator only. On the web page: `?prog=windup`.

## Playing

| Key | On foot | At the wheel |
|---|---|---|
| UP | walk while held | drive while held; let go, the car rolls to a halt |
| DOWN | step back while held | brake; pressed again when standing: back up |
| BACK, M | turn left, right | steer left, right |
| PRINT | into the nearest car (let go of UP first) | out, when slow enough |
| SHUTTER | roll a marble | horn: people and cars hurry away |
| POWER | pause; held 2 s: the end, back to the launcher if it started the game, or else off | the same |

Nothing moves with no key held (owner, 2026-12-24). Turning while UP is held is read as in `../drive`.

The yellow arrow points to the parcel, the green one to its letter box. The mainspring (bottom left) runs down in 90 seconds; a delivery
winds it by 33 seconds at first, 20 later on, and is worth 100 points times the deliveries in a row, up to 9. Taking a car with its driver
in it, bumping and toppling people make a mess: up to four vacuums come. Out of their sight it is forgotten. Caught, the postman loses the
parcel, the row and 15 seconds. A marble leaves a vacuum dizzy for five seconds. Five makes of car, from the tractor to the Comet.

## The cameras and the printer

- **Portrait**: BACK on the title opens the selfie lens. SHUTTER takes the picture for the postage stamp.
- **Picture postcards**: the second parcel, and every third one after it, is a picture to take with the front lens (M: the other lens;
  BACK: an ordinary parcel instead). The world waits meanwhile. Delivered, it earns 150 points more and hangs on every third roof in
  the town, the last four pictures in turn.
- **The sheet**: after a shift, PRINT held for a second prints the stamp, the figures and up to four pictures (the town if there are none),
  342 to 488 lines.

## Parts

| Path | What |
|---|---|
| `core/` | the game without hardware, `no_std`, integers only: `town.rs` (the map), `tiles.rs` (the ground, painted at the start), `game.rs` (the rules), `draw.rs`, `album.rs` (the player's pictures, the letters), `sheet.rs` (the printed page), `palette.rs`. Fixed point, polygon filler and letters are `../drive/core`'s |
| `core/tests/` | `cargo vpc test rust-sdk/windup/core` in the repository's folder: every crossing and shelf can be reached; each car taken, driven, backed up and left; a scripted driver's shifts; the traffic flows; the vacuums find a postman who stands still; random keys with overflow checks |
| `host/` | plays a script of keys and writes pictures, on this machine |
| `src/lib.rs` | the image: keys, screen, sound, sensors, printer through `../apx` |
| `run_emu_checks.sh` | a portrait and a walk, and a printed sheet, in the emulator |

`cargo build` makes `build/windup.elf`, for the launcher or `cargo vpc run windup --camera`.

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
second; at the wheel about 36 to 41 and 36 to 42, in other streets. [order-scenes](order-scenes) are the scenes it was chosen on
(`../order.sh windup`). On the camera (2026-12-24), title
screen, with the C SDK: 25.2 before, 27.7 after; with the Rust drivers, in the emulator, 27.7 and 30.6. On another camera
(2026-12-25, a build that tests itself, with 6.9 KB there): 24.7 on foot, one picture of two of the screen's, and the on-chip code intact after a
picture of the player. The build with 6 KB, `1aa5e55045c34689`: 29.4 and 29.7 on the title screen.

Memory: 1167 of the 4004 KB for the program and its heap, about 900 KB of it buffers (`../apx/apx.ld`).
