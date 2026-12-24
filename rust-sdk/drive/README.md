# Sunday Drive

A quiet drive through a small town, for the Vision Print Camera 211646, in Rust: no race, no clock. Streets with houses, shops, flats,
a market square, a park, a river with bridges, a ring road and a hill road; other cars, traffic lights, people on the pavements, day and
night. 3D in flat colours, drawn by the CPU (no floating point, no 3D hardware). RAM image: nothing is written to flash or card. The
game speaks French; its name on the screen is "Balade du dimanche".

![A street by day](shots/street.png) ![Night](shots/night-junction.png) ![The postcard, as the emulator draws it](shots/postcard-emu.png)

**Ran on the camera** on 2026-12-23, build `f1c0a1d16afd47e5`: everything works (figures below, "On the camera"). The one here,
`b09967d17d01b08b` (`cce7e6cf58a32291` until it could go back to the launcher, `02613229199cdb32` until the change of file format of 2026-12-24), has the printer in Rust, sets its pins up for a start from the flash and puts the UART on no pin. The owner tested the game
again the same evening, "it works perfectly" (build not noted, presumably `02613229199cdb32`). Town, names,
sounds and drawings are made up here. On the web page: `?prog=drive`.

## Keys

One key at a time is enough.

| Key | Driving | In the menu |
|---|---|---|
| UP | go; again, or held: cruise faster (30, 40, 50, 70, 90 km/h) | up |
| DOWN | brake while held (afterwards the car keeps the lower speed; braked to a stand it stays there); pressed again when standing: back up | down |
| BACK, M | steer left, right. With lane help, within 60 m of a junction: choose the way (arrow at the top; the other key takes it back) | change the line (M on ROULER, REMORQUAGE: choose) |
| SHUTTER | horn | choose |
| PRINT | from behind, or from the driver's seat | change the line |
| POWER | menu; held 3 s: the end, back to the launcher if it started the game, or else off | |

Menu: TRAJET (BALADE: just drive; LIVRAISONS: fetch a parcel, bring it to another street, an arrow points there), CONDUITE (AIDE DE VOIE:
you with lane help; SANS AIDE: without; AUTOMATIQUE: the car drives by itself), LUMIÈRE (day, dusk, night, a whole day in twelve
minutes), VITESSE (RÉGULATEUR: cruise; HAUT ENFONCÉ: UP is an accelerator to hold), REMORQUAGE (tow: back to the nearest road), CARTE
POSTALE (PRINT held a second there prints the view, the way driven on a map of the town and the distance; 500 lines).

Lane help keeps the car in its lane, slows for bends and for cars ahead, and lets the steering keys take over away from junctions. It does
not stop at red lights: that is the driver's job. Running one costs a remark.

### Two keys at once

The values of key pairs were measured on the camera (`re/keys/README.md`).

- DOWN, BACK, M and PRINT are read two at a time, through `apx::ladder`: brake and steer together.
- Beside UP, a second key moves the reading by little (BACK 15 counts, M 7; a held key's readings span 3 to 7). `core/src/beside.rs`
  reads it from fixed bands, so that with VITESSE on HAUT ENFONCÉ one thumb goes and the other steers. It prefers missing a key to
  inventing one: **steering right while UP is held is the weakest**, and with 3 counts of noise in the emulator it can be missed.
  It is only believed once UP alone has read 130 or more. SHUTTER beside UP sounds the horn; PRINT is not read, being too close to
  UP alone: hence M to the right and PRINT for the view (owner, 2026-12-24; the other way round before).
- DOWN cannot be read beside UP (2 counts): UP wins. DOWN pressed while SHUTTER is held is not read; a brake already on stays on.
- Beside POWER nothing can be read.
- The keys are read all through the picture, after each thing drawn (`multikeys::Reader`: it takes a reading that has ended and starts the
  next, inlined, because the functions of the SDK called that often cost the instruction cache more than one frame per second). For the horn, three
  readings within a millisecond are enough, and `apx::sound` starts a sound 2 ms ahead of the one being played, in what is already mixed.
  From press to horn: about 190 ms before (170 to 230 on the owner's recording of the camera, 158 to 216 in the emulator); 4 to 10 in the
  emulator since 2026-12-24, and 6 to 13 on the camera (five presses recorded by the owner, to 2 or 3 ms: the key's own click covers the
  first milliseconds; no crackle). Letting go takes 40: the decoder decides, so that a bouncing contact does not sound twice. In all it costs
  0.6 frame per second in 17.5.

## Parts

| Path | What |
|---|---|
| `core/` | the game without hardware, `no_std`, integers only: `city.rs` (generated), `map.rs`, `raster.rs` (convex polygons), `render.rs`, `car.rs` (bicycle model, engine, five gears, tyres, springs, collisions), `traffic.rs` (14 cars on lanes, lights), `game.rs`, `hud.rs`, `palette.rs`, `postcard.rs` |
| `core/tests/` | `cargo vpc test`: see below |
| `tools/gen_city.py` | writes the town; `--map FILE.png` draws a plan |
| `host/` | plays a script of keys and writes pictures, on this machine |
| `src/lib.rs` | the image: keys, screen, sound, printer through `../apx` |
| `run_emu_checks.sh` | prints the postcard and drives a few seconds in the emulator |
| `tools/fps.sh`, `tools/profile.sh` | frame times, and where they go |

`cargo build` makes `build/drive.elf`, for the launcher or `cargo vpc run drive --camera`.

How it keeps the pace: the town is 32 x 32 tiles of 32 m, drawn from far to near without a depth buffer up to about 190 m, where haze takes
over. Before drawing, the houses in view are projected from near to far onto a skyline of 40 columns, and tiles, houses, trees and parked
cars that lie wholly under it are left out (a test compares the pictures with and without).

## Measured (emu, 2026-12-23; the emulator's timing, not the camera's)

The frame times below were taken before the emulator modelled the camera's caches. With the later model (branch `check/emu-timing`), the
image that ran on the camera and this one both run at 11 to 19 frames per second on the title screen.

- Six minutes of town by itself, day and night, 12,242 frames: 28 to 45 frames per second over five-second windows, mean 35. 63 % of the
  frames under 30 ms, 34 % 30 to 35 ms, 3 % 35 to 40 ms, longest 38 ms. The ring road runs at 40 to 49.
- A frame: drawing 20.4 ms on average, 28.2 at most; colours to NV21 6.4 ms (`apx`; with the emulator's later model of the caches 14.0 ms, and 7.6 since the conversion of 2026-12-24). In the profile, filling
  polygons takes about 37 % of all time.
- Sound: no underrun in these runs.
- Memory: 1047 of the 4004 KB for the program and its heap, 192 KB of it the printer buffer and 368 KB the other buffers (`../apx/apx.ld`); the town is about 130 KB of the program.
- Postcard: 500 lines, 23 % heated, 32,000 pulses, longest 119 units (cap 120), head supply on 9.3 s; the passes the head got are those
  the stock loop would give, none differs. No paper, paper running out, hot head, wrong pins: refused or stopped as in photo-print.

Tests (`cargo vpc test rust-sdk/drive/core` in the repository's folder): the car (0 to 50 km/h in 4.3 s, 50 to 0 in 13.6 m); driving by itself for 200 minutes in twenty runs (129 km, 13
bumps, no red light run, 21 s with the car's middle off the asphalt); five minutes without help, one key at a time, by a scripted driver
(2 km, 2 s of them on the grass); the other cars (mean 36 km/h); no lane with anything solid in it; 90 minutes of random keys, with
overflow checks, and one of those runs twice the same; 6000 views from anywhere; the skyline test.

## On the camera

2026-12-23, build `f1c0a1d16afd47e5`, driven by the owner for about two minutes, from the program's log (five-second windows):

- 11 to 15 frames per second in the middle of town, 17 to 20 on the outer roads, up to 25 where little is in view; 29 to 30 in the menu.
  Drawing takes 18 to 61 ms of a driving frame, sending it to the screen 14.3 ms. The slowest frame took 99 ms.
- Sound: one underrun in 2251 blocks.
- Postcard: 500 lines and the 80-line feed, 32,000 pulses, longest 119 units, head supply on 11.0 s; thermistor 803 at the start, 749 at the lowest.

## Weak points

- The other cars are simple: now and then one passes a light just after it turned red, two meet on a corner, or, after 25 s in a knot,
  one is quietly put elsewhere. The self-driving car bumps something about once in a quarter of an hour.
- Turning right, the car's middle can brush the corner of the pavement. Houses are solid boxes for the bumper, trees thin posts.
- The engine is one saw-tooth voice.

## Speed: where the code is

The code a frame goes through is 160 KB, the CPU's code cache 8 KB: which functions fall on the same places of the cache changed the speed by
1 frame per second from one build to the next. Emulator, driving ahead, 2026-12-24, each step with those above it:

| Step | Frames per second |
|---|---|
| as it was | 15.9 |
| functions start on cache lines (`-falign-functions=16`) | 16.5 |
| the order of [code-order.ld](code-order.ld) | 17.2 |
| `l.cmov`, `l.ext*`, `l.sf*i`, `l.ror` allowed to the compiler (`re/cpu.md`: right on the camera) | 17.8 |
| multiply and divide in the place of the calls to them ([`cargo vpc`](../../tools/vpc/src/link.rs) does it after the link) | 18.6 |
| the 12 functions of [code-inside.ld](code-inside.ld), 6.9 KB, in on-chip RAM at `0x3500` | 20.1 (13 to 16 KB would give about 21) |

**On the camera** (2026-12-24), the ride by itself on the title screen, first ten seconds: 13.3 and 13.2 before, 17.5 and 17.0 with all this, of
which the on-chip RAM 2 (15.5 and 15.1 without it). Those builds still had the C SDK; with the Rust drivers, in the emulator, 14.4 before and
19.2 after, and nothing on a camera. **Unverified**: that the printer's part of the chip writes nothing to that RAM while it prints. The on-chip RAM and what is free in it: `re/cpu.md`. Three scenes choose the order and the functions ([order-scenes](order-scenes), `../order.sh drive`); three others gain as
much. Compiling `core/` for size (`opt-level = "s"`) made it slower.
