# Pocket Dimensional 1000 on the camera

Julien Dorra's photographic hunt (github.com/juliendorra/pocket-dimensional-1000) as they made it for this camera
(`camera/vision211646/landscape`, commit `409d040`, read on 2026-12-25), ported from C to Rust: the same rules, screens, sounds, texts and
receipt. It runs on the camera, receipt included.

**Licence: the game's repository has no licence file.** None of its C is here. `core/` is a port of it (same algorithms, same constants,
same results); `core/src/glyphs.rs` holds its 5 x 7 font as data, and `core/src/species.rs` the names and the bodies of its 237 species.
Julien Dorra is fine with the port being published, in this repository and on the emulator page (reported by the owner, 2026-12-21,
and for this version 2026-12-25).

## Playing

Aim at a detailed thing in front of something plainer. The screen shows the scene in false blue, the dimensional resonance (top right) and
two graphs of the detail, by columns at the bottom and by rows on the right, brighter where they cross the square in the middle; a pulse
quickens as the resonance rises. When the square stands out on both graphs the line at the top fills; after a second the screen turns
green, PRESENCE DETECTED. The shot is a 640 x 480 photograph, developed in a few seconds: its light, texture and colours choose one of 237
species in 12 families, which grows between the photograph's real edges. The analysis then shows the species' name and four readings, but
never the being itself: that is on the receipt only.

| Key | Action |
|---|---|
| SHUTTER or PRINT | the shot, if a presence is held; on the analysis, prints the receipt |
| BACK | on the analysis, drops the shot (so does a minute without a key); held 1 s while aiming, the other lens |
| M | French / English, also on the analysis; held 1 s, sound on / off |
| UP | while aiming, the lamp; it goes off by itself after 30 s, at the shot and on a change of lens |
| POWER held 1 s | back to the camera application if it started the program, or else off |

## Differences from Julien Dorra's version

- Theirs can keep the species met in the camera's flash (a build option, off by default). This one writes nothing to the flash, so
  the analysis does not say whether a species is new.
- The camera side is ours: `apx`'s sensors, capture and printer. So the end of the game (POWER held, the picture closing into an eye) is that of all our programs, and
  a page is not refused for being too dark.
- The printer's limit on the length of a job is 24 s instead of 18: a dark receipt takes 17.7 s in the emulator.

## Build and launch

```sh
cargo vpc build pd1000                                     # build/pd1000.elf
```

To start it on the camera: [`cargo vpc launch`](../../tools/vpc/README.md), or the [camera application](../camera-app/README.md), from the card.

`./run_emu_checks.sh` plays a game in the emulator. In the emulator's web page (`?prog=pd1000`) the buttons under the camera choose what
the emulated sensors see. The pictures in `shots/` come from the emulator, on a synthetic scene (`tools/gen_scene.py`).

## What is where

| Path | What |
|---|---|
| `core/` | `pd1000-core`, no_std, no allocation, no hardware: `aim.rs` (when a presence is held), `hunt.rs` (scan, anchors, development), `zone.rs` (which species a picture holds), `species.rs` (names and bodies), `anatomy.rs` and `relief.rs` (how they are drawn), `lcd.rs` (the screens), `receipt.rs` (readings and paper), `sound.rs`, `glyphs.rs` |
| `src/main.rs` | The camera program: screen, sound, keys, lamp, the camera and the print |

The receipt is 736 lines long, which `apx`'s feature `long-page` allows. On such a page the head's pulses get shorter as it warms up, as
in Julien Dorra's version.

What was tried and measured, with dates and builds: [history](../../docs/history/pd1000.md).
