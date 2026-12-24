# Pocket Dimensional 1000 on the camera

Julien Dorra's photographic hunt (github.com/juliendorra/pocket-dimensional-1000, read at commit `ba2c30fe`), as a RAM image for this
camera: the game's engine ported to Rust, the camera side taken from the C program photo-print (`re/printer/photo-print.md`). Done in a cloud session on 2026-12-21. **The owner
played the first build (`4edc72e47faaf1ed`) on the camera on 2026-12-21**, started from the memory card (with the SDK's C launcher; it printed a
500-line receipt, figures in `HISTORY.md`), and found the reticle movement of no use, which led to the
second build (fixed reticle, second analyser on the right, no wait and no limit between prints; `7b280a2871f4b44f`, started on the
camera over USB on 2026-12-21 at about 12:55). The owner's verdict on it: the fixed reticle is good and the right-hand analyser works,
but the two analysers met badly in the bottom-right corner and the detection was too easy. Hence the third build (`5039e744436d6767`, started on the camera over USB at about 13:04 and played by the owner: 420 s of measures in
`logs/pd1000-play-20261221-130508.log`, one shot printed): the corner holds a lock gauge, a presence needs a spot that stands out, held
1 s, and both analysers autoscale. In that session the game's own test fired 374 s of 420; the new rule held 23 s and locked 13 s.
The development took 6.3 s on the camera (2.3 s in `emu`). The current build adds the offer: SHUTTER develops and shows the
readings, PRINT prints (owner: printing at every shot wasted paper); it has not been run on the camera.
Everything else below
was checked on the host and in `emu`.

**Licence: the game's repository has no licence file.** Its C was read, not copied: nothing of it is in this repository. `core/` is a
port of it (same algorithms, same constants, same results) and `core/src/glyphs.rs` holds its 5 x 7 font as data. The author, Julien
Dorra, is fine with this port being published, in this repository and on the emulator page (reported by the owner, 2026-12-21).

## Playing

Aim the camera at detail (foliage, fabric, sharp edges). The screen shows the scene in the game's false blue, the dimensional resonance
of the square under the reticle (top right) and two detail analysers, one bar per column at the bottom and one per row on the right
side (the bars level with the reticle are drawn brighter); a pulse quickens as the resonance rises. The reticle stays at the centre:
turn the camera until the detail sits in it, the analysers show which way it lies. Texture everywhere is not enough: the reticle's
bars must stand well above the others on both analysers, a detailed thing against a plainer background. The percentage shows how
close the spot comes (the game's resonance scaled by how far it stands out). On such a spot the gauge in the bottom-right corner fills;
its dot shows where the strongest column and row cross, relative to the reticle (the box's centre). After 1 s held there the HUD turns green, PRESENCE DETECTED, with a beating contact sound. Press SHUTTER: the camera takes a
640 x 480 photograph and develops it (DEVELOPING, about 2 s: the engine finds the strong edges around the reticle and grows a being of
one of six families between them, drawn into the photograph, only on paper, never on the screen); a "dimensional receipt" is laid out
with the photograph, its four readings (earth tether, temporal drift, tachyon pulse, ubiquity) and an echo line. The screen shows the
readings: PRINT prints the receipt, any other key (or a minute) drops it (owner, 2026-12-21: printing at every shot wasted paper;
the first builds printed at once). After a print the screen says how it went for 3 s or until a key. The engine remembers the last twelve places: a place seen before gives
the same being back.

| Key | Action |
|---|---|
| SHUTTER | shoot and develop (only with a presence), then show the readings |
| PRINT, on the readings | print the receipt (no wait between prints and no limit on their number, as stock); any other key drops it |
| M | English / French |
| M held 1 s | sound on / off |
| BACK held 1 s | the other lens (front / selfie); forgets the places seen |
| POWER held 3 s | back to the launcher if it started the program, or else off: the screen goes dark at 3 s, the rest happens when the key is let go |

## Build and launch

```sh
make -C rust-sdk/pd1000                                    # build/pd1000.elf (Rust toolchain: ../toolchain)
.venv/bin/python tools/ramlaunch.py rust-sdk/pd1000/build/pd1000.elf    # the owner's decision, with the broker running
```

The built image is in Git (`build/pd1000.elf`; build `14c8492b1e52231b`, with the way back to the launcher and a screen that stays dark until its first picture, not yet run on the camera; until the change of file format of 2026-12-24 `7ff302303b9fe4c8`, rebuilt on 2026-12-23 with sensor selector 0 switched on and the printer's pins set up for a start from the flash (in an emulated one it takes a shot and prints it) and with `apx`'s sensor and printer code instead of the C files, and since with the UART on no pin; ran on the camera the same day, below), so the launch needs no toolchain.
Nothing goes to the flash or the card; a power cycle brings the stock firmware back. In the emulator:

```sh
python3 tools/gen_scene.py busy /tmp/busy.pgm
VPCEMU_TIMER3=1 VPCEMU_TE_MS=16.7 VPCEMU_SENSOR=1 VPCEMU_DVP=1 VPCEMU_PAPER=present VPCEMU_ADC1=812 \
  ../../emu/target/release/vpcemu build/pd1000.elf --scene /tmp/busy.pgm --key 5:SHUTTER:0.2 \
  --seconds 25 --paper /tmp/paper.png --wav /tmp/sound.wav --shot-every 1:/tmp/s -v
```

Pictures from the emulator, on a synthetic scene (`shots/`): the viewfinder locked (`viewfinder.png`, `viewfinder-fr.png`) and while the gauge fills (`viewfinder-locking.png`), the readings offered for printing after a shot (`offer.png`), the screen after
a print (`result.png`) and the receipt as the emulator's invented paper model draws it (`receipt-emu.png`).

In the emulator's web page (`emu`: `./build-web.sh && ./copy-assets.sh && ./serve.py`, then
http://127.0.0.1:8642/?prog=pd1000): the buttons under the camera choose what the emulated sensors see, your computer's camera
(grey, mirrored), a test scene or a picture file; the receipt grows above the camera. Checked in headless Chromium on 2026-12-21
(test scene: presence, shot, 500-line print at full speed; Chromium's fake camera reaches the viewfinder).

## What is where

| Path | What |
|---|---|
| `core/` | `pd1000-core`, no_std, no allocation: `hunt.rs` (scan, place memory, anchors, the six forms, development: the game's `hunt.c` and `place.h`), `lcd.rs` (viewfinder, `lcd.h`), `sound.rs` (the four 8 kHz cues, `sound.h`), `receipt.rs` (readings with the browser's rounding, the ticket layout of `web/game.js` and the grey curve of `web/thermal.js`), `glyphs.rs` |
| `check/` | Host crate that compiles the game's own C (`PD_UPSTREAM=…/pocket-dimensional-1000 cargo run --release -- FIXTURES`) and compares it with `core/` call by call |
| `src/lib.rs` | The camera program: screen (RGB565 to the panel's NV21 order as the game's `survey.c` does), sound (the SDK's speaker driver), keys, the camera (photo-print's `main.c` sequences around `apx`'s `sensor` and `capture`, Rust ports of its C files), the print (`apx`'s `printhead`, a port of `printer_stock.c`: a 500-line receipt and the stock 80-line feed) |
| `run_emu_checks.sh` | plays one game in the emulator, receipt included |
| `tools/gen_scene.py` | synthetic scenes for the emulator's capture block (`--scene`) |

## What was checked

- **The engine against the original C** (`check/`): 32 scenes (24 photographs, each at 320 x 240 and 640 x 480, and 8 synthetic ones), every
  public function (scan at every reticle position, palette, exposure, encounter, morphology, place memory across shots, LCD frames, the
  four sound cues): 49,864 comparisons, **0 different** (37,107 positions with a presence, 535 developments covering the six forms,
  406 encounters that recognised a place). A deliberate one-constant change in the Rust (1100 to 1101) gave 943 differences, so the
  comparison does see changes. The photographs come from the game's repository and are not here.
- **In the emulator** (12 runs with photo-print's checks, all passing on 2026-12-21; since 2026-12-23 only one short game, `./run_emu_checks.sh`; output in `emu-out/`, not in Git): a shot, the
  development and a 500-line print, twice in one run (the second recognised as a place seen before); a second print right after the first (no wait between prints, as stock: each print takes its pulse lengths from the head's temperature band and refuses at band 8; the first build waited 5 s, dropped on the owner's remark, 2026-12-21); the result screen;
  the other lens; no shot on a blank wall; paper absent (refused before heating), paper running out at 10 s and the head turning hot at
  10 s (stopped after 110 lines, no feed; 112 with the emulator rebuilt on 2026-12-21, and 114 for the first build on it, so the
  script's `steps:440` for these two runs now reports a difference that is only timing), too hot at the start (refused), PB6 found high at start (nothing done), a motor phase in
  the wrong state (printer refused for the launch; a latch in the wrong state was refused too until 2026-12-23, and now means a start from
  the flash: the pins are set up); French, sound off and power-off. photo-print's rules:
  every register write of the SDK against the list in `tools/sdk_writes.txt`, what is written while PB6 is high (only `printhead.rs`
  and the SDK files it calls), PA9 rising only in `strobe_pulse`, the motor phase sequence (2320 half-steps per print, the stock order),
  the disassembly (`check_disasm.py`: no register write from the game's Rust files, the three stock loops byte-identical, no problem),
  and the head: every pass of every line as the stock print loop would send it for the receipt in memory (500 lines, 0 differences;
  in the two-print run the first print is compared with the second receipt, so the receipt number's passes differ, as expected).
- **Speed in the emulator**: the viewfinder at about 11 to 12 frames per second (the sensor's own rate is about 12); development
  1.8 to 2.3 s; the print 9.35 s with PB6 on (32,000 strobes, at most 120 units each, 5.5 s of heating in all, as photo-print's 512-line
  photo scaled to 500 lines).

## Differences from the game

- The reticle is fixed at the centre (the game's camera ports fix its column; the first version here also moved its row with UP / DOWN,
  which the owner, having played it, found of no use, 2026-12-21). A second analyser, not in the game, runs down the right side: per
  3 rows, the bottom analyser's detail count over the reticle's 64-pixel width (`Profiles` and `Lcd::draw_side` in `core/src/lcd.rs`, drawn after the
  ported `draw`, so `check/` still compares the game's own screen). The corner covers the bottom analyser's last seven bins.
- A presence is harder than in the game (owner: "the detection is too easy", 2026-12-21): the game's `scan` reaches 100 on any
  texture. Here it also needs the reticle's bins to average at least 1.8 times the other bins on both analysers (`STANDOUT` in
  `src/lib.rs`), held for 1 s (`LOCK_MS`; the gauge drains twice as fast as it fills). The figures are first guesses: the image
  prints `scan`, both stand-out ratios and the lock once a second (`tools/apxd.py logs`) to tune them on the camera. In `emu` the
  test scene's checkerboard stands out about 4 times and locks; a scene textured all over scans 100 and stands out 1.0 times, never. No zoom (the browser's
  zoom changes the analysed scale; this camera has no optical zoom).
- The photograph is printed in grey through the stock 32-pass print loop (the game's `thermal.js` grey curve, `(l * 200 >> 8) + 10`)
  instead of the browser's dithering; the ticket is 500 lines (the stock limit is 512) with the photograph at 3/5 scale. The browser's
  fading of the print after 60 s is the paper's business here.
- When the photograph does not anchor (the camera moved between the scene and the photograph), the scene itself is developed and
  printed, as the game's camera ports do at 320 x 240.
- Sound through the SDK's speaker driver. The game's README warns that the reference audio driver writes 0x886c and 0x8874, which also
  reset the screen on the Action Vision: here the audio writes are the SDK's, as in the DOOM image, and DOOM played sound on
  this camera without trouble (owner); still unrun together with the sensors and the printer. Sound is stopped before every print.

## On the camera

Build `7ff302303b9fe4c8`, 2026-12-23 (test R2), started over USB: the first run here of `apx`'s sensor and printer code with this game. The owner tried the
live picture, a shot and its print, the other lens and power-off: "all worked". From the log of the first seconds: sensor 0 running, first frame 56 ms after
the capture was switched on, a presence locked at once. The rest of the log was not kept, so there are no figures for the print.

The emulator's sensors, capture block, TE line and thermal head remain invented models; their timing is not the camera's.
