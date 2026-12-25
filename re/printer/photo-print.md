# photo-print: take a photo and print it, like the stock camera

Notes of the C program `c-programs/photo-print/`, removed on 2026-12-23: its printer and photo code live on in Rust, in
`rust-sdk/apx/src/printhead.rs` and `photo.rs`, its checks in `rust-sdk/apx/tools/`. File names below are those of the C program, in Git up
to commit `c1ff899` (`git show c1ff899:c-programs/photo-print/printer_stock.c`).

*Named `printer5` until 2026-12-23; its logs and the build ids below are of that time.*

RAM image for the Vision Print Camera 211646, built on the standalone SDK like `../preview` and ../printer4, from
which it is assembled. **Not run on the camera yet.** Build `9c6f773345bd17e0`, file `build/PHOTO.APX`.

## What it does

| Key | Action |
|---|---|
| (start) | records the printer pins as found; if PB6 (head supply) reads high: drives PA9 low, writes nothing else, no key works (printer4's abort). Otherwise PA9 low, printer conditions checked, the **front** sensor (index 0) started as preview does and its live 320 x 240 picture shown, each frame started at the panel's TE event |
| SHUTTER | one 640 x 480 frame from the same sensor (scaler set to full size, second complete frame kept), capture stopped, turned into the 512 x 384 stock print buffer (`photo.c`), and **that buffer** shown in grey on the screen (nearest-neighbour to 320 x 240, chroma 128), with "PRINT 1S: PRINT" or "TOO DARK TO PRINT" and "BACK: LIVE" drawn on the screen copy only |
| PRINT held 1 s | only on a frozen photo: prints the buffer (512 lines) through printer4's copy of the stock gray print path, then the stock 80-line feed. The photo stays on screen |
| BACK | back to the live picture (capture restarted at 320 x 240, no sensor I2C) |
| DOWN held 1 s | feeds 160 lines (printer3's feed); in live mode the capture is stopped for the feed and restarted after |
| UP / M | the three log pages again / a status line |
| POWER held 3 s | power off |

5 s between jobs, at most 16 jobs per launch, as printer4. Reports on screen, over USB (`tools/apxd.py logs`) and the UART.

## Where things come from (stock addresses in `re/stock-211646.dis`)

- **Print path**: printer4's `printer_stock.c`, all its register code unchanged: gray job `0x0204ae8c`, print loop
  `0x0204ab68`, strobe `0x02049a00` (our single capped `noipa` helper), motor `0x0204a4e8`, feed `0x0204a75c`, I2C off/on around the job
  `0x0204bd14 -> 0x02033304` / `0x0204bd68 -> 0x020332d8`. The buffer is now passed in: one byte per dot, 384 rows of `lines` bytes, row k =
  dot k, column t = printed line t; pass p heats a dot when byte <= 8p (`0x0204ad70`).
- **Photo to buffer** (stock `0x0204bdd8` for a photo just taken, called at `0x02009780`; `0x0204bc00` for a file, `0x020098f4`):
  1. the JPEG decoder `0x02049b14` decodes straight to print size: picture wider than tall and not 4032 wide -> width
     `(3*w*128/h) & ~31` (`0x02049d18..0x02049d30`), height 384 (`0x02049d34`). **640 x 480 -> 512 x 384**, so a stock photo from this
     sensor prints 512 lines, not 672 (672 is the 4032-wide case). Grey = the decoded luma plane.
  2. contrast stretch `0x0204ba54`, copied exactly (decoded in the comment in `photo.c`): 64-bin histogram, 2 % cut at each end,
     map to 20..235.
  3. gray job, print mode 0: **no halftone** (`0x0204b7d4` runs only in mode 1, `0x0204bd18`), **no sharpening**.
  Ours: the capture block's 640 x 480 NV21 frame instead of a JPEG, scaled 4/5 bilinear (the hardware decoder's filter is not known), then
  the stock stretch. The stock raw-frame path `0x0204bee0` (scales to 672 x 384 with `0x0203f0c4`, no stretch) is not the one used for a
  photo just taken, so it was not followed.
- Before printing from a file, stock calls `0x0202feb0(0)` (capture off) at `0x0200980c`; photo-print stops the capture before the job and
  around a feed. No sensor power-down around a job was found in the stock path, so none is done.
- **Battery**: not implemented; the level is assumed as printer4 (level 4, b = 0). What was found: the battery device's ioctl `0x020026ec`
  averages ADC channels 9 and 11 over 16 samples, converts through a BootROM routine at `0x804` (via `0x02032cb0`), adds 20 and compares
  with the millivolt table `0x0206973c` = 3600, 3662, 3740, 3852, 3984 with +-30 hysteresis (state byte `0x020787b0`). The conversion is in
  the BootROM and was not read, and the battery device's open `0x02002a78` configures PE15 (which AGENTS.md says to leave alone), so a
  copy would be a guess.

## Orientation

- printer4's HELLO, after the mirror fix (dot k gets what was drawn at dot 383 - k), read correctly with the strip held **first printed line
  at the top, dot 383 at the left** (owner, 2026-12-20: "HELLO printed perfectly"). The emulator's `--paper` draws that view.
- Stock maps the photo as picture x = printed line, picture y = dot, top row = dot 0, left column printed first. In the strip view that is
  a pure quarter turn, no mirror: picture's left edge comes out first, picture's top on the dot-0 side (the right of the strip view).
- The capture buffer of sensor 0 is upright and not mirrored (owner, preview, with `turn_to_panel`; sensor register 0x31 = 0x07).
- So: **the photo prints upright and readable when the strip is turned a quarter turn anticlockwise from the way HELLO was read** (photo top
  towards the camera's dot-0 side). Pictures: `emu-out/testcard-print.png` (upright) and
  `emu-out/testcard-strip.png` (as it comes out: arrow pointing right, TOP reading top to bottom, not mirrored).
- If the owner finds it mirrored on paper, the fix is one line in `photo_make_print_buffer` (reverse k), nothing on the printer side.

## Limits (printer_stock.h) and why

- Per pulse 120 delay20 units (200 us at the camera's 1.667 us/unit), per line 7680 units: printer4's, unchanged.
- printer4 refused a buffer with more than 25 % of dot-passes heated. A photo after the stock stretch always has every dot at least
  2 passes (235 -> passes 30, 31), the emulator's test pattern gives 42 %, the test card 19 %. New limit **75 %**: a mostly black photo (covered
  lens: 90.6 % on the model) is refused with "TOO DARK TO PRINT"; stock has no such limit.
- Time caps from measured figures: 20.0 ms per printed line (printer4 on the camera, thermistor read after each line included) and
  13.34 ms per fed line (printer3). No line can take much more than 20.3 ms (64 strobes at the cap = 12.8 ms; printer4's densest line had
  12.56 ms of strobe). 512 lines -> about 10.4 s; print cap **14 s**, feed cap 3 s, **PB6 on at most 18 s** (the sum plus 1 s for the stock
  waits). Static asserts tie these together. Stock has no cap.
- Thermistor: printer4's rules kept (refuse at band 8 = ADC <= 404 at start, refuse readings >= 1000 or <= 50, stop when a reading after a
  line is band 8 or 60 counts below the start).
- PA9 may rise only in the capped strobe helper; checked statically and on every trace.

## RAM

`.large_buffer` (NOLOAD) at `0x02080000`: the 640 x 480 photo frame (460,800 bytes, luma + chroma), inside ramlaunch's zeroed
window `0x02080000 + 0x80000`. `.screen_buffer` in EXTRA_RAM from `0x02229280`: print buffer (196,608), panel frame, text frame, the two
live frames; ends `0x022cb880`, under the reservation end `0x022e0000` (linker assert). The manifest writer accepted it.

## Checks (host only)

`(cd ../../emu && cargo build --release -p vpcemu) && PATH=$PWD/../../.venv/bin:$PATH make && ./run_emu_checks.sh`

- `check_disasm.py`: every `l.mtspr` in the image: printer4's rules plus preview's for `sensor_stock.c` (bank D only, PD0
  kept) and `capture_stock.c`; `main.c`, `photo.c`, `stubs.c`, `stock_loops.S` write nothing. `sensor_stock.c` is compiled with
  `-fno-crossjumping`: GCC otherwise merged the tails of the two branches of `stk_select` (PD1 at 0x800c / the 0x8868 output) and the
  checker, which keeps one register state per instruction, could no longer name the register written there.
- `check_writes.py` on the emulator's write traces (15 runs, `run_emu_checks.sh`): printer4's checks, preview's sensor and
  capture lists, and a new list of what is written while PB6 is high (printer_stock.c, adc, watchdog, buttons, runtime only). What
  the SDK writes must be in `../../tools/sdk_writes.txt`, for these two checks.
- `check_head.py`: every pass the invented head model received equals the stock rule applied to the buffer the image held
  (dumped from memory at the end of the run).
- photo.c against an independent Python model (`photo_tools.py` `model`) on the frame the image really captured: equal
  byte for byte.
- `check_sensor_log.py`: the 349 sensor pairs as in the dump.
- The emulator's capture block delivers its own test pattern (grey ramp, white block at the left, black corner at the bottom left), not a
  picture file, so the test card goes through the model only (equal to photo.c above). An earlier version of these checks ran in a copy
  of the C emulator with a picture input; that copy is deleted, and a picture input in `lab.rs` would be the thing to add.

## Risks, before the first launch

- **Heat**: 512 lines in one go against printer4's 48. Per-pulse and per-line caps unchanged, but the head and battery see ten times the
  energy in a row. The 60-count thermistor stop may end a long photo early on the camera (it is an assumption, not a measured curve).
- Battery sag over 512 lines is unknown; the strobe time does not follow it (the level is assumed).
- USB is not polled during a job (about 12 s); `apxd.py` may lose the device meanwhile. The watchdog is fed.
- The 640 x 480 scaler setting has run on the sister camera's SDK path only, never on this camera; live mode returns after BACK without
  sensor re-init (preview's automatic restart is the fallback).
- PD13/PD15 are shared with the sensor I2C: the stock off/on of the I2C route around the job is copied (printer4), and the capture is off.

## On the camera (2026-12-21)

- Build `9c6f773345bd17e0`, launched 00:42 (`logs/printer5-20261221-004224.log`, not in Git): a photo taken with the front sensor and
  printed: 512/512 lines and the 80-line feed, 32768 pulses, 5.58 s of strobe, longest 200 us, PB6 on 12.8 s, paper 0 throughout,
  thermistor 806 at the start, 752 lowest during the print, 746 just after (6 counts from the 60-count stop).
- That 60-count stop came from printer4 and is not stock (the stock has no heat history and no wait between prints, only a band per job
  that shortens the pulses, refusing at band 8): build `7fc284493cb1d4e7` drops it and keeps the band-8 stop after each line (owner).
- Build `9be6f7994dbb615e`: M switches between the two sensors while live (preview's sensor start); launched before its emulator
  checks finished, at the owner's request; they then all said "problems: none".
- Owner: "it's all perfect" (the printed photo, its orientation, the switch).

## Start from the flash (2026-12-23, emulator only)

Until then every printing program refused all jobs after a start from the flash: the stock boot's printer init (`0x0204a9dc`) has not run, so
PB5 is not a high output (`pst_check` 8). `pst_cold_setup` now does that init, but for the moment PB6 is raised (`0x0204aa28`) and PA9 left
high (`0x0204ab54`). It acts only when PB5 is not a high output and PB6 reads low; in a start from RAM it writes nothing. The `zero` case
starts from pins that are inputs with pull-ups, so each write shows; the real state at power-on is unknown. It replaces the `latchlow` case.

## Print darkness: stock's settings, and ours against them (2026-12-24, emulator)

- Settings sector `0x1f8000`, item 37 = print density, item 38 = print mode. This camera's dump has **High and greys** (the stock menu
  says so in the emulator); with the sector's checksum spoiled the menu says **Normal and dot print**, which is what the stock
  "Default setting" function (`0x0200316c`) writes.
- The stock firmware printed a JPEG from the card in the emulator (Play back, SHUTTER; `--paper`, `--head-log`). `camera.elf`
  printing the same file: at Normal, pulses 250..290 us, 16.8 ms of strobe a line; at High 295..335 us and 19.7 ms, as stock
  (19.75 ms; mean heating per dot 3.389 ms in both). `camera-app`'s default is High since.
- Not compared: the stock firmware lengthens its pulses when the battery is below full (`0x0204ac3c`: 27 units or more); ours does not.
