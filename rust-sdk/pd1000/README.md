# Pocket Dimensional 1000 on the camera

Julien Dorra's photographic hunt
([pocket-dimensional-1000](https://github.com/juliendorra/pocket-dimensional-1000)) as they made
it for this camera (`camera/vision211646/landscape`, with the title and the collection of
`recovery/permanent`, commit
[`456fe5a`](https://github.com/juliendorra/pocket-dimensional-1000/commit/456fe5a)), on the parts
their programs share ([printer-cam-lib](https://github.com/juliendorra/printer-cam-lib), commit
`e409781`), ported from C to Rust: the same rules, screens, sounds, texts and receipt.

**Licence: MIT, Copyright (c) 2026 Julien Dorra**, for the game and for printer-cam-lib:
[LICENSE-pocket-dimensional-1000](LICENSE-pocket-dimensional-1000). None of their C is here.
`core/` is a port of it (same algorithms, same constants, same results); `core/src/glyphs.rs`
holds their 5 x 7 font as data, `core/src/species.rs` the names and the bodies of the 237 species,
and `core/src/splash.bin` the picture of the title.

## Playing

Aim at a detailed thing in front of something plainer. The screen shows the scene in false blue,
the dimensional resonance (top right) and two graphs of the detail, by columns at the bottom and
by rows on the right, brighter where they cross the square in the middle; a pulse quickens as the
resonance rises. When the square stands out on both graphs the line at the top fills; after a
second the screen turns green, PRESENCE DETECTED. The shot is a 640 x 480 photograph, developed in
a few seconds: its light, texture and colours choose one of 237 species in 12 families, which
grows between the photograph's real edges. The analysis then shows the species' number (DID, its
dimensional ID), its name and four readings, but never the being itself: that is on the receipt
only.

| Key | Action |
|---|---|
| SHUTTER or PRINT | the shot, if a presence is held; on the analysis, prints the receipt |
| BACK | on the analysis, drops the shot (so does a minute without a key); held 1 s while aiming, the other lens |
| M | French / English, also on the analysis and the alert; held 1 s, sound on / off |
| UP | while aiming, the lamp; it goes off by itself after 30 s, at the shot and on a change of lens |
| POWER, held 1 s | the end |

## The collection, on the memory card

The species met are kept in **`APPS/pd1000.sav` on the card** (any case), from the analysis on,
even if the receipt is not printed. The analysis and the receipt say NOUVELLE / NEW or CONNUE /
KNOWN, and the analysis how many of the 237 are met. Without a card, or when it cannot be read or
written, the game plays the same and says NON SAUVÉE / UNSAVED. Nothing is written to the camera's
flash.

The file is 1024 bytes: the same list twice, each in a sector of its own with its CRC-32
(`core/src/collection.rs`). One is written and read back before the other is touched, so a power
cut leaves at least one whole; a damaged one is put right at the next analysis. A file in which
neither is right, or which is not of this game, is not written over: the game then says NON SAUVÉE
until it is removed.

## When the receipt stops

A printed receipt returns straight to the viewfinder. Otherwise an alert says at which stage it
stopped and why, how many lines were printed and fed, the head's thermistor and a number for the
reason. BACK closes it, as does a minute without an answer. When something can still be done,
PRINT does it once, five seconds later at the earliest: the remaining lines (after too much heat),
the remaining feed, the whole receipt again (new roll), or a print that had not begun.

## Differences from Julien Dorra's version

- Theirs keeps the collection in the camera's flash, sixteen records in each of two sectors; here
  it is a file on the card, with one record in each of two sectors.
- Theirs turns each picture into NV21 for the screen, which has one colour for 2 x 2 pixels: the
  letters, with strokes 2 pixels wide, take some of the colour beside them. Here every pixel has
  the colour their game draws: all its screens together have 143, so a pixel goes to the screen as
  the number of its colour, a byte, and the screen's hardware looks it up. Only while POWER closes
  the picture is it NV21, the only kind `apx` draws the eye on.
- The camera side is ours: `apx`'s sensors, capture, keys and printer. So the end of the game
  (POWER held, the picture closing into an eye) is that of all our programs, in the place of their
  gauge of 1.5 s, and a sensor that does not start gives one line, ERREUR CAPTEUR.
- `apx`'s printer does not refuse a page for being too dark, so the alert never says so.
- The alert's ADC is the lowest reading of the print, where theirs is the last one; both are the
  hot one after a stop for heat. `apx` does not report the half-steps of the motor nor the dots
  heated: the check of a finished print, and what allows a further attempt, count lines and pulses
  only.
- `apx` stops a job after 24 s; theirs has no limit. In the emulator the receipt takes 17.4 s, and
  18.7 s if it were all black, so the limit does not cut it.
- Their program for updating the camera over USB is left out.

## Build and launch

```sh
cargo vpc build pd1000                                     # build/pd1000.elf
```

To start it on the camera: [`cargo vpc launch`](../../tools/vpc/README.md), or the [camera
application](../camera-app/README.md), from the card.

`./run_emu_checks.sh` plays two games in the emulator; `cargo vpc test rust-sdk/pd1000/core`, from
the repository's folder, tests the collection's file on volumes in memory, with the power going at
any write. In the emulator's web page (`?prog=pd1000`) the buttons under the camera choose what
the emulated sensors see. The pictures in `shots/` come from the emulator, on a synthetic scene
(`tools/gen_scene.py`); `tools/gen_collection.py` makes a collection.

## What is where

| Path | What |
|---|---|
| `core/` | `pd1000-core`, no_std, no allocation, no hardware: `aim.rs` (when a presence is held), `hunt.rs` (scan, anchors, development), `zone.rs` (which species a picture holds), `species.rs` (names and bodies), `anatomy.rs` and `relief.rs` (how they are drawn), `lcd.rs` (the title and the screens), `receipt.rs` (readings and paper), `alert.rs` (a receipt that stops, and what can be done), `collection.rs` (the file of the species met), `sound.rs`, `glyphs.rs` |
| `src/main.rs` | The camera program: screen, sound, keys, lamp, the card, the camera and the print |

The receipt is 736 lines long, which `apx`'s feature `long-page` allows. On such a page the head's
pulses get shorter as it warms up, as in Julien Dorra's version.

What was tried and measured, with dates and builds: [history](../../docs/history/pd1000.md).
