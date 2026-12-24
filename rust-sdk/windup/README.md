# Windup Post

A game seen from above, for the Vision Print Camera 211646, in Rust. A clockwork postman carries parcels through a town of toys laid out on
a rug: cardboard roads, wooden blocks for houses, a ribbon for a river with rulers for bridges. They walk, or borrow any tin car they
like. Whoever makes a mess is tidied away by the robot vacuums. Name, town, figures, sounds and drawings are made up here. RAM image:
nothing is written to flash or card, and the best score is forgotten at power-off.

![Title](shots/title.png) ![A street](shots/street.png) ![A vacuum](shots/vacuum.png)

**Emulator only so far** (2026-12-24). On the web page: `?prog=windup`.

## Playing

| Key | On foot | At the wheel |
|---|---|---|
| UP | go, until DOWN | go, until DOWN |
| DOWN | stop; held: step back | brake; pressed again when standing: back up |
| BACK, PRINT | turn left, right | steer left, right |
| M | into the nearest car | out, when slow enough |
| SHUTTER | roll a marble | horn: people and cars hurry away |
| POWER | pause; held 3 s: the end, back to the launcher if it started the game, or else off | the same |

UP need not be held, so one key at a time is enough; steering beside UP is read as in `../drive`.

The yellow arrow points to the parcel, the green one to its letter box. The mainspring (bottom left) runs down in 90 seconds; a delivery
winds it by 33 seconds at first, 20 later on, and is worth 100 points times the deliveries in a row, up to 9. Taking a car with its driver
in it, bumping and toppling people make a mess: up to four vacuums come. Out of their sight it is forgotten. Caught, the postman loses the
parcel, the row and 15 seconds. A marble leaves a vacuum dizzy for five seconds. Five makes of car, from the tractor to the Comet.

## Parts

| Path | What |
|---|---|
| `core/` | the game without hardware, `no_std`, integers only: `town.rs` (the map), `tiles.rs` (the ground, painted by the compiler), `game.rs` (the rules), `draw.rs`, `palette.rs`. Fixed point, polygon filler and letters are `../drive/core`'s |
| `core/tests/` | `make test`: every crossing and shelf can be reached; each car taken, driven, backed up and left; a scripted driver's shifts; the traffic flows; the vacuums find a postman who stands still; random keys with overflow checks |
| `host/` | plays a script of keys and writes pictures, on this machine |
| `src/lib.rs` | the image: keys, screen, sound through `../apx` |
| `run_emu_checks.sh` | starts it in the emulator and walks a few seconds |

`make` builds `build/windup.elf`, for the launcher or `tools/ramlaunch.py`.

## Measured (emulator, 2026-12-24; not the camera's timing)

25 to 36 frames per second over five-second windows, longest frame after the start 41 ms; the rules take 3.5 to 5 ms of a frame, drawing 9
to 20. No sound underrun. The scripted driver delivers 8 to 17 parcels in four minutes.
