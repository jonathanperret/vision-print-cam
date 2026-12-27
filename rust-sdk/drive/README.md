# Sunday Drive

A quiet drive through a small town, for the Vision Print Camera 211646, in Rust: no race, no clock. Streets with houses, shops, flats,
a market square, a park, a river with bridges, a ring road and a hill road; other cars, traffic lights, people on the pavements, day and
night. 3D in flat colours, drawn by the CPU (no floating point, no 3D hardware). RAM image: nothing is written to flash or card. The
game speaks French; its name on the screen is "Balade du dimanche".

![A street by day](shots/street.png) ![Night](shots/night-junction.png) ![The postcard, as the emulator draws it](shots/postcard-emu.png)

It runs on the camera. Town, names, sounds and drawings are made up here. On the web page: `?prog=drive`.

## Keys

One key at a time is enough.

| Key | Driving | In the menu |
|---|---|---|
| UP | go; again, or held: cruise faster (30, 40, 50, 70, 90 km/h) | up |
| DOWN | brake while held (afterwards the car keeps the lower speed; braked to a stand it stays there); pressed again when standing: back up | down |
| BACK, M | steer left, right. With lane help, within 60 m of a junction: choose the way (arrow at the top; the other key takes it back) | change the line (M on ROULER, REMORQUAGE: choose) |
| SHUTTER | horn | choose |
| PRINT | from behind, or from the driver's seat | change the line |
| POWER | menu; held 1 s: the end, back to the camera application if it started the game, or else off | |

Menu: TRAJET (BALADE: just drive; LIVRAISONS: fetch a parcel, bring it to another street, an arrow points there), CONDUITE (AIDE DE VOIE:
you with lane help; SANS AIDE: without; AUTOMATIQUE: the car drives by itself), LUMIÈRE (day, dusk, night, a whole day in twelve
minutes), VITESSE (RÉGULATEUR: cruise; HAUT ENFONCÉ: UP is an accelerator to hold), REMORQUAGE (tow: back to the nearest road), CARTE
POSTALE (PRINT held a second there prints the view, the way driven on a map of the town and the distance; 500 lines).

Lane help keeps the car in its lane, slows for bends and for cars ahead, and lets the steering keys take over away from junctions. It does
not stop at red lights: that is the driver's job. Running one costs a remark.

### Two keys at once

The values of key pairs were measured on the camera (`re/keys/README.md`).

- Which keys are down is the library's to say (`apx::decoder`, [re/keys](../../re/keys/README.md)): brake and steer, go and steer, and the horn with either. PRINT and DOWN beside UP, and two keys beside UP, are told only on a camera whose calibration has them.
- The keys are read all through the picture, after each thing drawn (`multikeys::Reader`: it takes a reading that has ended and starts the
  next, inlined, because functions called that often cost the instruction cache more than one frame per second). The horn follows the same keys as
  the rest.

## Parts

| Path | What |
|---|---|
| `core/` | the game without hardware, `no_std`, integers only: `city.rs` (generated), `map.rs`, `raster.rs` (convex polygons), `render.rs`, `car.rs` (bicycle model, engine, five gears, tyres, springs, collisions), `traffic.rs` (14 cars on lanes, lights), `game.rs`, `hud.rs`, `palette.rs`, `postcard.rs` |
| `core/tests/` | `cargo vpc test`: see below |
| `tools/gen_city.py` | writes the town; `--map FILE.png` draws a plan |
| `host/` | plays a script of keys and writes pictures, on this machine |
| `src/lib.rs` | the image: keys, screen, sound, printer through `../apx` |
| `run_emu_checks.sh` | prints the start of the postcard and drives a few seconds in the emulator |
| `tools/fps.sh`, `tools/profile.sh` | frame times, and where they go |

`cargo build` makes `build/drive.elf`, for the card's `APPS` folder or `cargo vpc run drive --camera`.

How it keeps the pace: the town is 32 x 32 tiles of 32 m, drawn from far to near without a depth buffer up to about 190 m, where haze takes
over. Before drawing, the houses in view are projected from near to far onto a skyline of 40 columns, and tiles, houses, trees and parked
cars that lie wholly under it are left out (a test compares the pictures with and without).

## Tests

`cargo vpc test rust-sdk/drive/core` in the repository's folder: the car (0 to 50 km/h in 4.3 s, 50 to 0 in 13.6 m); driving by itself for 200 minutes in twenty runs (129 km, 13
bumps, no red light run, 21 s with the car's middle off the asphalt); five minutes without help, one key at a time, by a scripted driver
(2 km, 2 s of them on the grass); the other cars (mean 36 km/h); no lane with anything solid in it; 90 minutes of random keys, with
overflow checks, and one of those runs twice the same; 6000 views from anywhere; the skyline test.

## Weak points

- The other cars are simple: now and then one passes a light just after it turned red, two meet on a corner, or, after 25 s in a knot,
  one is quietly put elsewhere. The self-driving car bumps something about once in a quarter of an hour.
- Turning right, the car's middle can brush the corner of the pavement. Houses are solid boxes for the bumper, trees thin posts.
- The engine is one saw-tooth voice.

## Speed: where the code is

The code a frame goes through is 160 KB, the CPU's code cache 8 KB: which functions fall on the same places of the cache changed the speed by
1 frame per second from one build to the next. Emulator, driving ahead, each step with those above it:

| Step | Frames per second |
|---|---|
| as it was | 15.9 |
| functions start on cache lines (`-falign-functions=16`) | 16.5 |
| the order of [code-order.ld](code-order.ld) | 17.2 |
| `l.cmov`, `l.ext*`, `l.sf*i`, `l.ror` allowed to the compiler (`re/cpu.md`: right on the camera) | 17.8 |
| multiply and divide in the place of the calls to them ([`cargo vpc`](../../tools/vpc/src/link.rs) does it after the link) | 18.6 |
| 12 functions, 6.9 KB, in on-chip RAM at `0x3500` | 20.1 (13 to 16 KB would give about 21) |

[code-inside.ld](code-inside.ld) stops at `0x4cff` to leave the BootROM's stack and variables alone. Only a game's own functions may go there: the start-up
runs before `main` puts them in place (`vpc` refuses others). The on-chip RAM and what is free in it: `re/cpu.md`. Three scenes choose the order and the
functions ([order-scenes](order-scenes), `../order.sh drive`). Compiling `core/` for size (`opt-level = "s"`) makes it slower.

What was tried and measured, with dates and builds: [history](../../docs/history/drive.md).
