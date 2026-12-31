# Printer Cam Face Remix (Cadavre exquis) on the camera

Julien Dorra's [printer-cam-face-remix](https://github.com/juliendorra/printer-cam-face-remix)
(commit [`ee97a3a`](https://github.com/juliendorra/printer-cam-face-remix/tree/ee97a3a), with their
[printer-cam-lib](https://github.com/juliendorra/printer-cam-lib) at `e409781`), ported from C to
Rust: the same screens, texts, detection of the eyes, mixes and printed strip.

Take a portrait of someone with the lens on the front, then a selfie. The program finds the eyes in
both, levels the faces, mixes them, and prints three variations of the mix on one strip.

![The three mixes in the review](shots/mosaic.png)

## Using it

The oval turns green when the eyes were found in two pictures in a row; only then does SHUTTER take
the photo. The selfie comes next, then the review.

| Key | Action |
|---|---|
| SHUTTER | takes the photo; in the review, the next kind of mix: slices, mosaic, vertical halves |
| UP, DOWN | in the review, the three variations together or one of them larger |
| PRINT | in the review, prints the three, with 5 s of rest between them |
| BACK | in the review, takes the selfie again; from the selfie, starts again from the first portrait; during a rest, the parts left are not printed |
| M | French / English |
| POWER held 1 s | back to the camera application if it started the program, or else off |

A minute without a key in the selfie or in the review starts again from the first portrait. A print
that stops says why, with the lines and the feed done. If the paper or the heat stopped it, PRINT
does what is missing, once, 5 s later at the soonest: the lines left, the feed left, or the part
again if the paper ran out in it. The other parts then follow.

The rests between the parts are the original's pauses with the printer off, not moments to tear the
paper: tear at the end, once the strip has been fed past the tear bar.

Nothing is saved, as in the original: the portraits are in memory only, and are wiped after the
strip, on a new start and at the end.

## Differences from Julien Dorra's version

- Each pixel of the screen has the 16-bit colour that the original draws. The original then sends
  its screens as NV21, one colour for 2 x 2 pixels, which alters the colours of letters 2 pixels
  wide; here they go as colour numbers, looked up by the screen's hardware. Only while POWER closes
  the picture into an eye are they sent as NV21, the one form `apx` draws the eye on.
- The camera side is `apx`'s: the sensors with their exposure, the capture, the keys, the printer
  and the watchdog. A key pressed while a picture is searched is not lost; one pressed during longer
  work does not count, as in the original.
- POWER is that of all our programs: 1 s, the picture closing into an eye, instead of 1.5 s with a
  gauge. The screen of a sensor that fails says `1 S` accordingly.
- That screen has the error and the build, without the original's registers and I2C details.
- A printer whose pins are not at rest at the start has no page of its own: PRINT then shows the
  alert that the printer is not available.
- While a page is printed, the head's pulses do not get shorter as it warms up: `apx` does that for
  pages longer than 512 lines only.
- `apx` stops a job after 18 s with the head's supply on (alert E8). The original has no such limit;
  a part takes about 9 s.
- `apx` counts the lines, the pulses and the feed, and these are checked after each part. The
  original also checks the dots heated, the half steps and the readings of the paper sensor.
- The ADC value in an alert is the lowest of the job where the original has the last.
- Left out: the hand-over to their updater over USB, the diagnostic build (`--report`), the mixer
  for the web and the phone, and the kit for the Mac.

## Memory and time

The program takes 2.9 MB of the 4 MB there are, of which 0.8 MB are the detection models; about 1.1
MB of heap is left, which it does not use. The processor has no floating point: as in the original,
everything is in integers. In the emulator a live picture takes about 0.11 s, search of the eyes and
drawing included, and the three prints are computed in 1.9 s before the head heats.

## Build and launch

```sh
cargo vpc build face-remix                                 # build/face-remix.elf
```

To start it on the camera: [`cargo vpc launch`](../../tools/vpc/README.md), or the
[camera application](../camera-app/README.md), from the card.

`./run_emu_checks.sh` plays a session in the emulator, with a head that gets hot in the first part.
The pictures in `shots/` come from the emulator.

## What is where

| Path | What |
|---|---|
| `core/` | `face-remix-core`, no_std, no allocation, no hardware: `tracker.rs` (the eyes), `compose.rs` (levelling and mixes), `lcd.rs` and `glyphs.rs` (drawing), `screens.rs`, `paper.rs` (heat, and what may be done after a print that stopped) |
| `core/models/` | The detection models, below |
| `src/main.rs` | The camera program: lenses, keys, screens in order, the strip |
| `scenes/`, `tools/scenes.py` | Two portraits for the emulator's sensors, and what enlarges them for it |

What was tried and measured, with dates and builds: [history](../../docs/history/face-remix.md).

## Credits and licences

- The program, its library and its font: Julien Dorra, MIT licence,
  [LICENSE-face-remix](LICENSE-face-remix).
- `core/models/facefinder`, the trees that find a face: Nenad Markuš's
  [pico](https://github.com/nenadmarkus/pico) (`core/facefinder`), unchanged, MIT licence,
  [PICO-LICENSE](core/models/PICO-LICENSE).
- `core/models/pupils.bin`, the trees that find the pupils: `cascade/puploc` of Endre Simo's
  [Pigo](https://github.com/esimov/pigo) v1.4.5, MIT licence,
  [PIGO-LICENSE](core/models/PIGO-LICENSE), as Julien Dorra packed it (`web/models.py`): the header
  dropped, each displacement kept as the square root of its value on a signed byte. The same file is
  the `puploc.bin` of Nenad Markuš's [picojs](https://github.com/nenadmarkus/picojs) examples.
- `scenes/hopper.png`: Grace Hopper, US Navy, by way of
  [matplotlib](https://github.com/matplotlib/matplotlib); `scenes/collins.png`: Eileen Collins,
  NASA, by way of [scikit-image](https://github.com/scikit-image/scikit-image). Both are in the
  public domain, cropped by Julien Dorra; neither person nor agency endorses this program.
