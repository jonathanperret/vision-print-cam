# Windup Post

A game seen from above, for the Vision Print Camera 211646, in Rust. A clockwork postman carries parcels through a town of toys laid out on
a rug: cardboard roads, wooden blocks for houses, a ribbon for a river with rulers for bridges. They walk, or borrow any tin car they
like. Whoever makes a mess is tidied away by the robot vacuums. Name, town, figures, sounds and drawings are made up here. RAM image:
nothing is written to flash or card; the best score and the pictures are forgotten at power-off. In French ("Poste à ressort") or English:
UP or DOWN on the title.

![Title](shots/title.png) ![A street](shots/street.png) ![A vacuum](shots/vacuum.png) ![The sheet](shots/sheet.png)

It runs on the camera, cameras and printer included. On the web page: `?prog=windup`.

## Playing

| Key | On foot | At the wheel |
|---|---|---|
| UP | walk while held | drive while held; let go, the car rolls to a halt |
| DOWN | step back while held | brake; pressed again when standing: back up |
| BACK, M | turn left, right | steer left, right |
| PRINT | into the nearest car (let go of UP first) | out, when slow enough |
| SHUTTER | roll a marble | horn: people and cars hurry away |
| POWER | pause; held 1 s: the end, back to the camera application if it started the game, or else off | the same |

Nothing moves with no key held. Turning while UP is held is read as in `../drive`.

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
| `run_emu_checks.sh` | a portrait and a walk, in the emulator |

`cargo build` makes `build/windup.elf`, for the card's `APPS` folder or `cargo vpc run windup --camera`.

## Speed

Functions in on-chip RAM, an order for the others, multiply and divide without calls, as in [`../drive`](../drive/README.md). [order-scenes](order-scenes) are the scenes the
choice was made on (`../order.sh windup`).

What was tried and measured, with dates and builds: [history](../../docs/history/windup.md).
