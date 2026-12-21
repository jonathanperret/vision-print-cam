# Pocket Dimensional 1000 on the camera

Julien Dorra's photographic hunt (github.com/juliendorra/pocket-dimensional-1000, read at commit `ba2c30fe`), as a RAM image for this
camera: the game's engine ported to Rust, the camera side taken from `printer5/`. Done in a cloud session on 2026-12-21. **Not run on the
camera yet**: everything below was checked on the host and in `emu-rs`.

**Licence: the game's repository has no licence file.** Its C was read, not copied: nothing of it is in this repository. `core/` is a
port of it (same algorithms, same constants, same results) and `core/src/glyphs.rs` holds its 5 x 7 font as data. The author, Julien
Dorra, is fine with this port being published, in this repository and on the emulator page (reported by the owner, 2026-12-21).

## Playing

Aim the camera at detail (foliage, fabric, sharp edges). The screen shows the scene in the game's false blue, the dimensional resonance
of the square under the reticle (top right) and a 100-bar detail analyser (bottom); a pulse quickens as the resonance rises. When the
patch is rich enough the HUD turns green, PRESENCE DETECTED, with a beating contact sound. Press SHUTTER (or PRINT): the camera takes a
640 x 480 photograph, a being of one of six families grows between its real edges (only on paper, never on the screen) and a
"dimensional receipt" comes out with its four readings (earth tether, temporal drift, tachyon pulse, ubiquity) and an echo line. The
screen then shows the readings until a key is pressed (or 6 s). The engine remembers the last twelve places: a place seen before gives
the same being back.

| Key | Action |
|---|---|
| SHUTTER or PRINT | shoot and print (only with a presence; at least 5 s after the end of the last print; at most 16 prints per launch) |
| UP / DOWN | move the reticle up or down (hold to keep moving) |
| M | English / French |
| M held 1 s | sound on / off |
| BACK | re-centre the reticle |
| BACK held 1 s | the other lens (front / selfie); forgets the places seen |
| POWER held 3 s | power off |

## Build and launch

```sh
make -C rust-sdk/pd1000                                    # build/pd1000.elf + build/pd1000.manifest.json (Rust toolchain: ../toolchain)
.venv/bin/python tools/ramlaunch.py rust-sdk/pd1000/build/pd1000.manifest.json    # the owner's decision, with the broker running
```

The built image is in Git (`build/pd1000.elf`, its manifest and segments; build `4edc72e47faaf1ed`), so the launch needs no toolchain.
Nothing goes to the flash or the card; a power cycle brings the stock firmware back. In the emulator:

```sh
python3 tools/gen_scene.py busy /tmp/busy.pgm
VPCEMU_TIMER3=1 VPCEMU_TE_MS=16.7 VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_PAPER=present VPCEMU_ADC1=812 \
  ../../emu-rs/target/release/vpcemu-rs run build/pd1000.manifest.json --scene /tmp/busy.pgm --key 5:SHUTTER:0.2 \
  --seconds 25 --paper /tmp/paper.png --wav /tmp/sound.wav --shot-every 1:/tmp/s -v
```

Pictures from the emulator, on a synthetic scene (`shots/`): the viewfinder (`viewfinder.png`, `viewfinder-fr.png`), the screen after
a print (`result.png`) and the receipt as the emulator's invented paper model draws it (`receipt-emu.png`).

In the emulator's web page (`emu-rs`: `./build-web.sh && ./copy-assets.sh && ./serve.py`, then
http://127.0.0.1:8642/?prog=pd1000): the buttons under the camera choose what the emulated sensors see, your computer's camera
(grey, mirrored), a test scene or a picture file; the receipt grows above the camera. Checked in headless Chromium on 2026-12-21
(test scene: presence, shot, 500-line print at full speed; Chromium's fake camera reaches the viewfinder).

## What is where

| Path | What |
|---|---|
| `core/` | `pd1000-core`, no_std, no allocation: `hunt.rs` (scan, place memory, anchors, the six forms, development: the game's `hunt.c` and `place.h`), `lcd.rs` (viewfinder, `lcd.h`), `sound.rs` (the four 8 kHz cues, `sound.h`), `receipt.rs` (readings with the browser's rounding, the ticket layout of `web/game.js` and the grey curve of `web/thermal.js`), `glyphs.rs` |
| `check/` | Host crate that compiles the game's own C (`PD_UPSTREAM=…/pocket-dimensional-1000 cargo run --release -- FIXTURES`) and compares it with `core/` call by call |
| `src/lib.rs` | The camera program: screen (RGB565 to the panel's NV21 order as the game's `survey.c` does), sound (the SDK's speaker driver), keys, the camera (printer5's `main.c` sequences around its unchanged `sensor_stock.c` and `capture_stock.c`), the print (printer5's `printer_stock.c`, unchanged: `pst_job` with a 500-line receipt and the stock 80-line feed) |
| `src/hw_sys.rs` | bindgen of printer5's three headers |
| `run_emu_checks.sh`, `tools/p5check.py` | printer5's checks on this image (below) |
| `tools/gen_scene.py` | synthetic scenes for the emulator's capture block (`--scene`) |

## What was checked

- **The engine against the original C** (`check/`): 32 scenes (24 photographs, each at 320 x 240 and 640 x 480, and 8 synthetic ones), every
  public function (scan at every reticle position, palette, exposure, encounter, morphology, place memory across shots, LCD frames, the
  four sound cues): 49,864 comparisons, **0 different** (37,107 positions with a presence, 535 developments covering the six forms,
  406 encounters that recognised a place). A deliberate one-constant change in the Rust (1100 to 1101) gave 943 differences, so the
  comparison does see changes. The photographs come from the game's repository and are not here.
- **In the emulator** (`./run_emu_checks.sh`, 12 runs, all passing on 2026-12-21; output in `emu-out/`, not in Git): a shot, the
  development and a 500-line print, twice in one run (the second recognised as a place seen before); the 5 s cooldown; the result screen;
  the other lens; no shot on a blank wall; paper absent (refused before heating), paper running out at 10 s and the head turning hot at
  10 s (stopped after 110 lines, no feed), too hot at the start (refused), PB6 found high at start (nothing done), a motor phase or the
  latch in the wrong state (printer refused for the launch); French, sound off and power-off. printer5's rules, through `tools/p5check.py`:
  every register write against the DOOM image's (234 registers, no problem), what is written while PB6 is high (only `printer_stock.c`
  and the SDK files it calls), PA9 rising only in `strobe_pulse`, the motor phase sequence (2320 half-steps per print, the stock order),
  the disassembly (`check_disasm.py`: no register write from the game's Rust files, the three stock loops byte-identical, no problem),
  and the head: every pass of every line as the stock print loop would send it for the receipt in memory (500 lines, 0 differences;
  in the two-print run the first print is compared with the second receipt, so the receipt number's passes differ, as expected).
- **Speed in the emulator**: the viewfinder at about 11 to 12 frames per second (the sensor's own rate is about 12); development
  1.8 to 2.3 s; the print 9.35 s with PB6 on (32,000 strobes, at most 120 units each, 5.5 s of heating in all, as printer5's 512-line
  photo scaled to 500 lines).

## Differences from the game

- The reticle moves up and down only; its column is fixed at the centre, as in the game's own camera ports. No zoom (the browser's
  zoom changes the analysed scale; this camera has no optical zoom).
- The photograph is printed in grey through the stock 32-pass print loop (the game's `thermal.js` grey curve, `(l * 200 >> 8) + 10`)
  instead of the browser's dithering; the ticket is 500 lines (the stock limit is 512) with the photograph at 3/5 scale. The browser's
  fading of the print after 60 s is the paper's business here.
- When the photograph does not anchor (the camera moved between the scene and the photograph), the scene itself is developed and
  printed, as the game's camera ports do at 320 x 240.
- Sound through the SDK's speaker driver. The game's README warns that the reference audio driver writes 0x886c and 0x8874, which also
  reset the screen on the Action Vision: here every audio register write is one the DOOM image also makes, and DOOM played sound on
  this camera without trouble (owner); still unrun together with the sensors and the printer. Sound is stopped before every print.

## Risks before the first launch

- Never run on the camera. The sensor, capture and printer code is printer5's, unchanged and proven there ("it's all perfect"), but
  this program drives it in a new combination (sound, the game's computation between frames, a 500-line receipt).
- The emulator's sensors, capture block, TE line and thermal head are invented models; their timing is not the camera's.
- The paper's darkness for a given heat is invented in the emulator; the receipt's greys on real paper are unknown.
