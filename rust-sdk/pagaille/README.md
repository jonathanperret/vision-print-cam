# La Grande Pagaille

Silly races in odd vehicles, for the Vision Print Camera 211646, in Rust: eight circuits from Normandy to Mars, eight vehicles from a bathtub
on wheels to a helicopter, five opponents and two commentators who do not help. In the spirit of Big Red Racing (Big Red Software, Domark,
1995); everything here, land, vehicles, names, jokes and sounds, is made up for this game. It speaks French. 3D in flat colours, drawn by the CPU (no
floating point, no 3D hardware). RAM image: nothing is written to flash or card, so records last until the power goes.

![Mars](shots/mars.png) ![The lake](shots/lac.png) ![A diploma for giving up, as the emulator draws it](shots/diplome-emu.png)

**Ran on the camera** on 2026-12-24, build `48e8f2c6ebe35dc2`: two minutes of the title's race by itself, read over USB (figures below). Nobody has
played it there yet, nor looked at the screen, heard it or printed. On the web page: `?prog=pagaille`.

## Keys

| Key | Racing | In the menu |
|---|---|---|
| BACK, M | steer left, right | change the line |
| DOWN | brake while held; standing: back up | down |
| UP | turbo while it lasts (it fills up again by itself, faster with slides and hops) | up |
| SHUTTER | horn: whoever is close ahead moves over | start |
| PRINT | from behind, or from the driver's seat | change the line |
| POWER | pause; held 2 s (a gauge fills up): the end, back to the launcher if it started the game, or else off | |

The vehicle accelerates by itself, because a second key beside UP is hard to read on this key ladder (`../drive/README.md`, "Two keys at once") and
braking and steering together is not. With GAZ on `△`, UP is the accelerator and SHUTTER the turbo.

Menu: ÉPREUVE (COURSE SIMPLE; COUPE DU JAMBON: the eight circuits in order, each with its own vehicle, points 10 7 5 3 2 1; CONTRE LA MONTRE: alone),
CIRCUIT, ENGIN (those that can go there), NIVEAU, GAZ. PRINT held a second over the results prints a diploma; in the pause, one for giving up.

## Parts

| Path | What |
|---|---|
| `core/` | the game without hardware, `no_std`, integers only: `tracks.rs` (the circuits: points, ramps, colours, what stands about), `world.rs` (land and road made from them), `race.rs` (how vehicles move, the others, collisions), `vehicles.rs`, `models.rs` (their shapes), `render.rs`, `game.rs` (menu, cup, camera), `talk.rs` (the commentators), `hud.rs`, `palette.rs`, `diploma.rs`. Fixed point, polygons and the keys beside UP come from `../drive/core` |
| `core/tests/` | `cargo vpc test rust-sdk/pagaille/core` in the top folder: every vehicle gets round every circuit, six finish together, a whole cup, eight times six minutes of random keys with overflow checks, the road stays clear of itself and of the edge, the lines fit their box |
| `host/` | plays a script of keys and writes pictures on this machine; `pagaille-host laps`: lap times of all vehicles on all circuits |
| `src/lib.rs` | the image: keys, screen, sound, printer through `../apx` |
| `run_emu_checks.sh`, `tools/profile.sh` | prints a diploma and drives a few seconds in the emulator; where the time goes |

How it works: the land is 64 x 64 cells of 10 m, two flat triangles each, drawn from far to near up to 170 m without a depth buffer. The road is
cut along those triangles when the circuit is loaded, so that it lies on them exactly and each piece is drawn with its cell. So are the vehicles, with the cell three
metres nearer than theirs. A new circuit is a dozen points and some colours in `tracks.rs`.

## Measured (emulator, 2026-12-24; its timing, not the camera's)

- 14 frames per second on the starting grid with everybody in view, 19 to 29 driving; drawing takes 22 to 59 ms on average, 62 at most.
- Loading a circuit: 0.5 to 0.9 s, the first picture included. No sound underrun.
- Memory: 949 of the 4004 KB for the program and its big buffers; the circuits are on the heap besides.
- Diploma: 512 lines, 23 % heated, 32,768 pulses, longest 118 units, head supply on 12.2 s.
- A lap takes the computer drivers about 60 to 95 s, a race two laps.

## On the camera

2026-12-24, build `48e8f2c6ebe35dc2`, from the program's log (five-second windows), the title's race on Le Bocage for 105 s:

- 12.0 to 15.7 frames per second, the longest frame 95 ms. Drawing takes 49 to 66 ms on average, 78 at most; sending to the screen 7.8 ms.
- The first circuit and picture: 831 ms. Sound: no underrun in 1652 blocks.

## Weak points

- It is slow with everybody in view: 12 frames per second.

- How hard the opponents are was set by calculation, not by playing.
- Vehicles that follow closely, between the camera and the player's, are not drawn.
- Off the road one can cut corners, but only the way round counts: the next points of the road are looked for near the last one.
