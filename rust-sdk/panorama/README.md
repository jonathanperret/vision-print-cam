# Panorama

[Julien Dorra's Panorama](https://github.com/juliendorra/printer-cam-panorama) for this camera,
commit `50d67b6`, with their [printer-cam-lib](https://github.com/juliendorra/printer-cam-lib) at
`e409781`, ported from C to Rust: 2 to 20 shots are joined in memory, with a live view that says
where to move, and printed as one strip, up to 1.1 m, in contours or in greys. The same screens,
texts (French and English), keys, algorithms, constants and printed lines. The shots are only in
memory: the paper is the one copy.

![Sweeping](shots/sweep.png) ![A shot waiting](shots/held.png) ![The preview](shots/preview.png)

![A print of three shots](shots/print.png)

(Pictures of the emulator, on an invented scene.) It runs in the emulator; what is known of it on
the camera is in the [history](../../docs/history/panorama.md).

**Licence**: MIT, Copyright (c) 2026 Julien Dorra, [LICENSE](LICENSE): for `core/`, a port of their
code, the 5 x 7 font included, and for `src/main.rs`, whose order of things is theirs.

## Using it

| Key | Live | Preview |
|---|---|---|
| UP, DOWN | before the first shot: the way to sweep | the style |
| SHUTTER | takes the first shot; keeps the one that waits; or joins what is on the screen as it is | the next shot alone; held 0.7 s, the whole |
| BACK | drops the shot that waits; or undoes the last one | a new panorama: the shots are lost |
| PRINT | from 2 shots on, the preview | prints the whole |
| M | French or English | the same |
| POWER held 1 s | back to the camera application if it started the program, or else off | the same |

On the side the sweep comes from, 40 % of the picture is the end of the last shot. Move the camera
as the arrows say; as soon as a picture fits, it freezes and waits for a yes. The twentieth shot
opens the preview by itself. A long panorama is first shown shot by shot. After a print that
stopped, the screen says why, and offers the lines that are left, or all of them on a new roll.

## Differences from the original

- The sensors, the capture, the keys and the printer's driver are `apx`'s. The print is
  `Printer::print_rows` (feature `print-rows`), with the checks of our other prints but the limit
  on the whole time: the count of lines bounds it.
- The screen is sent as colour numbers, which its hardware looks up, not as NV21: every pixel has
  the RGB565 colour that the original draws before it converts, where NV21 has one colour for four
  pixels. Only the picture that closes while POWER is held is NV21.
- POWER and the end are those of all our programs, with the picture closing into an eye; the
  original has a gauge and 1.5 s.
- Every contour style has its own buffer, and all six of smoothing 11 are made together. The
  original has room for three to eight. The masks are the same; more styles are ready after a long
  sweep.
- The way to the original's USB updater is left out, and the screen for a sensor that does not work
  says what our driver knows.
- A strobe that does not obey is the only fault said as HEATING STOPPED: `apx` has no budget of
  pulses besides its limits per pulse and per line.

## Build, launch, check

```sh
cargo vpc build panorama            # build/panorama.elf
cargo vpc test rust-sdk/panorama/core
./run_emu_checks.sh                 # three runs in the emulator
```

To start it on the camera: [`cargo vpc launch`](../../tools/vpc/README.md), or the [camera
application](../camera-app/README.md), from the card. A print of more than 20 s needs the
emulator's `--long-print`.

| Path | What |
|---|---|
| `core/` | `panorama-core`, no_std, no allocation, no hardware: `stitch.rs` (registration, joins, undo), `guide.rs` (where to move), `raster.rs` (lines of the paper), `engrave.rs` (contours), `cache.rs` (the styles, made meanwhile), `alert.rs` (after a print that stopped), `screens.rs` and `lcd.rs` (the screens), `glyphs.rs` |
| `src/main.rs` | the program: keys, live view, preview, print |
| `tools/gen_scenes.py` | what the lens sees during a sweep, for the emulator |

The buffers take 3.2 MB of the 4 MB a program may have. What was compared with the C, and how long
things take: [history](../../docs/history/panorama.md).
