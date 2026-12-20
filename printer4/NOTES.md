# printer4: the first print, a 48-line test pattern through the stock print path

A RAM image for the Vision Print Camera 211646, step 4 of the printer work after [printer3](../printer3/NOTES.md). **PRINT held 1 s**
prints a 48-line test pattern (about 6 mm) through a copy of the stock gray print path, then makes the stock 80-line feed; **DOWN held
1 s** feeds 160 lines (printer3's feed). **Built and run in the emulator only (2026-12-20). It has never run on the camera.** It is the
first image that raises the strobe PA9. No flash, SD, camera or printer driver of the SDK is linked.

Labels: **stock** = read from `re/mine.dis` at the address given (`sh re/printer/dis.sh START END`); **SDK** = read from
[appotech-sdk](../appotech-sdk); **device** = measured on the camera in steps 1-3; **inference** = reasoned, not read; **assumption** =
chosen without evidence.

## Files

| File | What |
|---|---|
| [printer_stock.c](printer_stock.c), [printer_stock.h](printer_stock.h) | Every register write, one stock address each; the print loop, the strobe helper, the limits |
| [main.c](main.c) | Start-up, keys, screen, report pages. No register write |
| [gen_pattern.py](gen_pattern.py) | The pattern in the stock buffer layout: writes [pattern.inc](pattern.inc) (built into the image) and `emu-out/pattern-intended.png`; also the PNG writer of the checks |
| [stock_loops.S](stock_loops.S) | Byte copies of the stock busy loops `delay20` 0x020499c0 (the strobe timer), `delay_ms` 0x020272d8, `delay500` 0x02049984 |
| [../emu-rs/core/src/lab.rs](../emu-rs/core/src/lab.rs) | The emulator's bench models used here (until 2026-12-21 a copy of the C emulator in `emu-copy/`; the checks now run in `../emu-rs`, whose bench models give the same traces, see [../emu-rs/core/src/lab.rs](../emu-rs/core/src/lab.rs)): printer3's plus `VPCEMU_ADC1_AT=T:n` (the thermistor reading changes at T) and `VPCEMU_HEAD=file`, an **invented** head model (below). The same head model also draws the paper (`--paper FILE.png`, `emu-out/RUN-paper.png`; on the local web page `?prog=printer4`): dot 383 on the left and the first line on top, the orientation in which this pattern reads correctly, as on the real print |
| [check_head.py](check_head.py) | Rebuilds from the head log what the head received, compares it pass by pass with the stock rule, draws the "printed" PNG |
| [check_writes.py](check_writes.py), [check_disasm.py](check_disasm.py), [run_emu_checks.sh](run_emu_checks.sh) | printer3's checks, extended for the strobe, latch, clock, data and I2C |

Build: `cd printer4 && PATH=$PWD/../.venv/bin:$PATH make`; checks: `(cd ../emu-rs && cargo build --release -p vpcemu-rs) && ./run_emu_checks.sh` (about 70 s).

## The stock print path (stock unless marked)

- **Caller** 0x0204bc00: decodes the JPEG, contrast stretch 0x0204ba54 (output 20..235), then I2C off (0x0204bd14 -> 0x02033304 ->
  0x0202b648: `0x02027f98(18, 0)` = 0x8348 bits 0..2 := 0 at 0x020281b0, then 0x9094 &= ~0x80 at 0x0202b674), masks 13 interrupt sources
  (0x0204bd34 -> 0x02049fe0), gray job 0x0204ae8c (print mode 0) with density = settings byte +124, mode +123, battery level +1
  (0x020098e4..0x020098ec), then I2C back on (0x0204bd68 -> 0x020332d8 -> 0x0202b588: route 3, pins back to the controller, 0x9094 |= 0x80).
- **Job** 0x0204ae8c: PA7 input (0x0204aee0), PB6 high (0x0204aef4), `delay20(50)`, PD15 then PD13 GPIO outputs low (0x0204af04..0x0204af48),
  `delay20(500)`, paper (0x0204af54; 1 -> return 8), thermistor band (0x0204af68; 8 -> return 9), battery level byte == 1 -> return 11
  (0x0204af78), supply routine 0x0204a454(1) (phases low, PB6 high, `delay500(20)`), print 0x0204ab68; on 8 (paper out) exit without the
  feed (0x0204afac..0x0204afb4); feed 40 x two calls of 0x0204a75c with `delay500(120)` = 80 lines (0x0204afb8..0x0204afe0); every exit:
  phases low, PB6 low twice (0x0204afe8, 0x0204b008).
- **Print loop** 0x0204ab68 (args buffer, mode, density, width, height, battery): buffer = `height` (384) rows of `width` bytes, row k =
  dot k, column = printed line (0x0204acdc..0x0204ace8). The band is read again at its start (0x0204abd0; 8 -> return 255) and fixes the
  strobe count for the whole print. Per line (column): two half-lines (r20 = 0, 1); per half-line 32 passes; per pass:
  1. motor 0x0204a4e8(pass + 32 x half) (0x0204ad2c): one half-step at 0, 16, 32, 48 only (4 per line), `delay500(20)` each, same table
     and order as the feed, own cycle byte 0x02082e82 (entries 0..3 with flag 0, 4..7 with flag 1, flag toggled at arg 48);
  2. shift 384 bits (0x0204ad38..0x0204adc0): **dot 383 first, dot 0 last** (pointer starts at the last row, steps back one row per bit);
     per bit PD15 (0x800c bit 15) = 1 for a dot on (0x0204ad78..0x0204ad84) else 0 (0x0204ad8c..0x0204ad9c), then PD13 high and low with no
     wait (0x0204ada0..0x0204adbc). A bit counter zeroed per half-line (0x0204acf8) selects **even dots in half-line 0, odd dots in
     half-line 1** (0x0204ad4c..0x0204ad68; 384 is even, so the parity is per position). A dot is on when its byte <= 8 x pass (table
     0x0204abb4, compare 0x0204ad70): byte v heats in 32 - ceil(v/8) passes;
  3. latch: PB5 low then high, about three instructions apart (0x0204adc4..0x0204adec);
  4. strobe 0x02049a00 (0x0204ae0c): PA9 high, `delay20(count)`, PA9 low, with count = (dots >> 3) + 3 x (t + b + 8 + 9 x density), at most
     8000 (0x0204adf0..0x0204ae04); t from the band (0: 24; 1, 2: 20; 3: 16; 4: 8; 5: 4; 6, 7: -8; 0x0204abe8..0x0204ac38), b from the
     battery level (> 3: 0; 3: 9; 2: 12; 1: 15; 0: 24; 0x0204ac3c..0x0204ac6c). A strobe is fired even when no dot is on.
  After each half-line: watchdog feed (0x0204ae18), paper read (0x0204ae1c; 1 -> return 8).
- PD15 is left at its last bit after a pass. No heat history, no duty limit, no thermistor read during the print.

## What the image does

1. Snapshot "found", start-up, snapshot. **PB6 reads high: ABORT**: PA9 is driven low (new in printer4, see deviations) and nothing else
   on the printer side is written, no key works.
2. PA9 driven low (printer1's stock steps); `pst_check` (reads only): PB6, PA9, the four phases low outputs, **PB5 a high output** (as the
   stock boot leaves it, 0x0204aaf0..0x0204ab0c); the pattern's share of heated dot-passes <= 25 %. Screen shows what PRINT and DOWN do.
3. **PRINT held 1 s** (released since the last press, >= 5 s after its end), `pst_job(print)`:
   check again; PA6 set up, 4 thermistor readings (supply off); PA7 input; I2C off as stock; watchdog selector 4 manual; **PB6 high**;
   `delay20(50)`; PD15, PD13 outputs low; `delay20(500)`; paper (refuse 1), thermistor (refuse band 8, failed, >= 1000 or <= 50); phases
   low, `delay500(20)`; then the print loop as above for 48 lines, with base count 96 at band 0 (battery level 4, density 0); then the
   80-line feed (paper read per line, printer3's); every path from PB6 high on: PA9 low, phases low, PB6 low twice, watchdog back to the
   SDK's, PD13/PD15 pin registers, I2C route and controller back to their entry values, PA7 and PA6 back.
4. **DOWN held 1 s**: the same without the print and without touching I2C/PD13/PD15: 160 lines (printer3).
5. Report on screen (outcome, lines printed/fed, strobes and longest pulse, total heat time, band, paper, thermistor, pin state) and in the
   SDK log (per press: lines, half-steps, passes, strobe count, total and max units and their time on the camera, max per line,
   dot-strobes, base count, band, thermistor at the job's start, print's start, after each line min/max/last, before/after with supply
   off, paper at each step, times, pin snapshots, I2C registers before/after).

### The strobe, and the hard limits (printer_stock.h, each with a `_Static_assert` where it is a constant)

- **One place raises PA9**: `strobe_pulse` (noipa, so the compiler cannot drop the cap). It clamps to `PST_STROBE_UNITS_MAX` = 120
  delay20 units, returns without raising PA9 unless PB6 reads high and PA9 is an output with no force-high or function bit, raises PA9,
  runs the stock `delay20`, clears PA9. 120 = the stock maximum at band 0, battery level > 3, density 0, with at most 192 dots in a pass:
  (192 >> 3) + 96 = 150 us nominal, **200 us at the measured 1.667 us per unit**.
- Per line at most 64 x 120 = 7680 units (12.8 ms); the print stops if a line would exceed it (cannot happen with the cap).
- Band: read at the job's start and at the print's start as stock; the second fixes the count (stock). **Our additions**: a thermistor
  read after every line; stop when it fails, is >= 1000 or <= 50, is band 8, or is more than 60 counts below the print's start (about 8 C
  at 811 if the Silvergear's NTC model applied: assumption).
- Time: no half-line after 2.5 s of print, no feed line after 3 s, PB6 at most 6 s (expected on the camera: print about 1 s, feed 1.07 s).
- Watchdog selector 4 (0.46 s per the SDK's figure for another board, **unverified here**), fed per half-line while printing (stock place)
  and per line while feeding. The SDK image runs polled: startup.S clears the vendor interrupt bit and no interrupt handler is installed
  (SDK), so no interrupt can stretch a pulse.
- Pattern: refused if more than 25 % of its dot-passes heat. This one: 4392 of 18432 pixels dark (23.8 %), 134088 of 589824 dot-passes
  (22.7 %); its densest line has all 384 dots (the 1-line borders), at most 192 per half-line.

### The pattern (gen_pattern.py)

Black = byte 20 (29 passes: the most stock gives any dot, its stretch output's minimum), white = 255 (no pass; stock's white 235 gets 2).
Rows across the head = dots, columns = lines: a 1-line border at the start and end plus 2-dot borders at dots 0-1 and 382-383; an 8 x 8
square at dots 4..11 (marks the dot-0 side); bars 1, 2, 3, 4, 6, 8, 12, 16 dots wide along the paper (lines 12..35); "HELLO" in the 5x7
font at 4x (glyph columns along the head from dot 140, glyph rows along the paper, top of the letters printed first); a gray wedge of
bytes 20, 80, 140, 200 (29, 22, 14, 6 passes). If E and L come out mirrored, dot 0 is on the other side from the assumed one.

### PA9 polarity: high = heat (inference, with the evidence)

1. The stock computes the length of the PA9-high interval from the number of dots on (more dots, longer: supply drop), the temperature
   band (hotter, shorter), the battery level (lower, longer) and the density setting (0x0204abd0..0x0204ae0c, 0x02049a00). Those are
   heating-time corrections; the PA9-low time (shifting and motor) has no such correction.
2. The Silvergear, with the same strobe pin, pulses PA9 high in its strobe routines (0x02051dd8 on, 0x02051dfc off, silver.dis) and its
   init ends with PA9 low (0x02054188, stock_model.py); the SDK's printer.c for that board also heats with PA9 high (`pin(0,0x200,1)` ...
   `pin(0,0x200,0)`, lines 288-293).
3. Against it: this camera's boot init ends with PA9 HIGH (0x0204ab54), which device step 1 saw. With PB6 low that is harmless if PB6
   powers the head; but the stock's first job after boot then raises PB6 with PA9 still high, and the first latch of the first pass
   happens before the first strobe ends PA9 high, so stock would heat its first pass for a few ms longer (a vendor slip, inference).
   If PA9 were active low, every stock job would heat whatever is latched during all shifting and motor time.
4. Device: step 2 had PB6 high 1.4 ms and step 3 about 2.2 s with PA9 low; the owner saw the paper come out smoothly. No marks were
   reported, but the latch contents were unknown (probably empty), so this is weak evidence.

### Deviations from stock

1. PA9 is a low output before PB6 rises (stock leaves it high from boot until its first strobe ends); and in the PB6-found-high abort PA9
   is driven low (printer3 wrote nothing there).
2. Strobe cap, per-line budget, PB6/PA9 checks in the strobe helper; thermistor read after every line with stop rules; implausible
   readings refused; time caps; pattern heat limit.
3. Battery level fixed at 4 (stock boot value 0x0200030c; no battery check, stock returns 11 at level 1) and density 0 (the stock
   default, settings item 37 via 0x02005850, is not known; 0 is the least heat if it is never negative).
4. Interrupts not masked (none enabled in the SDK image). I2C route and controller and PD13/PD15 restored to their found values rather
   than by re-running the stock I2C set-up (same registers, same order).
5. Paper read after every feed line (stock's feed loop does not look); the 80-line feed is skipped when the print stops for any reason
   (stock skips it on paper out).
6. The shift loop is C, not the stock instructions: same writes in the same order per bit, timing per bit differs a little (print speed
   only, not heat). Line period in the emulator 16.75 ms (camera unknown, probably about 20 ms).
7. Watchdog selector 4 manual (stock: whatever the runtime set).

## Checks (build `0f0b4f62a0ba6701`; `./run_emu_checks.sh` repeats them; all report `problems: none`)

- **Emulator runs** (`emu-out/`, 16): `zero`, `stocklike` (PRINT; DOWN 1.1 s after the end ignored; DOWN 160 lines; PRINT again),
  `pa9input`, `poweroff`: 48 lines printed + 80 fed, 512 half-steps per print window, PB6 on 1.695 s emulated. `short`: DOWN 640
  half-steps. `nopaper`, `hot` (ADC 400), `thermopen` (1010), `thermshort` (30): PB6 up < 1 ms, refused, no step, no pulse.
  `paperout` (paper ends at 4.5 s): stopped after line 23's first half-line (94 half-steps, 1504 pulses), no feed, PA9 low.
  `hotmid` (812, then 740 from 4.5 s): stopped after 24 lines. `pb6high`: abort, only PA9-low writes. `motorhigh`, `motorhighE`,
  `latchlow` (PB5 low), `ones`: refused, PB6 never written.
- **Reconstructed print**: [emu-out/printer4-zero-printed.png](emu-out/printer4-zero-printed.png), and
  [emu-out/printer4-zero-printed-compare.png](emu-out/printer4-zero-printed-compare.png) (intended above, reconstructed below, red =
  mismatch: none). check_head.py, every printing run: every latch after exactly 384 clocks with PA9 low and PB6 high; 64 pulses per line,
  each after its pass's latch, none with PB6 low or a clock edge inside; the latched dots of all 3072 passes equal the stock rule
  (dot parity per half-line, byte <= 8p); pulse lengths = (dots >> 3) + 96 units (1.3909 us per unit in the emulator, spread < 0.05 %);
  longest 120.0 units; max 7536 units per line; 310592 units per print = 518 ms of strobe on the camera.
- **writes-report.txt**: PA9 rises in 0x8000 only in strobe_pulse, never in pull-up/force-high, ends low in every run; PB5, PD13, PD15 only
  by the head functions; 0x8348 and 0x9094 only by i2c_off and the restores; phases only by motor_half_step/motor_all_off, in the stock
  table order (print and feed continue the cycle), never with PB6 low; PB6 windows under the cap; end state = start state but PA9, PA7 and
  the screen pins.
- **disasm-report.txt**: exactly one PA9-set site in the image (strobe_pulse, 0x0218381c), preceded by the compare with 0x78 and the PB6
  read and followed by the clear; one PB6-set site (pst_job); PB5/PD13/PD15 writes only in the head functions; stock loops
  byte-identical; no `l.mtspr` in main.c, stubs.c, stock_loops.S.
- The head model is **invented** (usual 384-dot head: shift on PD13 rising edge, latch while PB5 low, heat while PA9 high with PB6 high);
  "stage n = buffer row n" follows from the stock order, which physical side dot 0 is on is unknown.
- `.venv/bin/python tools/ramlaunch.py printer4/build/printer4.manifest.json --dry-run`: plan printed, no USB.

## Risks (inference unless marked)

- **Polarity**: argued above; if PA9 were active low, the latched dots would heat between pulses for the whole print (about 1 s).
- **Overheating a line**: per dot at most 29 strobes of <= 200 us per line (about 5.8 ms), as stock gives its darkest pixel at band 0 and
  density 0; stock prints 672 such lines, we print 48. The real head rating is unknown.
- **Battery sag**: up to 192 dots at once for 200 us; stock's battery correction is not applied (we use the smallest count). A weak battery
  could brown out; the print would then be pale or the camera reset (pin state after a reset unknown).
- **Paper sticking / jam**: no jam detection; the 2.5 s print cap and 6 s supply cap bound it.
- **Crash with PA9 high**: watchdog selector 4 resets within about 0.46 s (unverified); state after reset unknown.
- **Orientation**: the text may come out mirrored or upside down; the dot-0 square tells which side dot 0 is.
- **Stop inside a line** (paper out): the print cycle byte is not advanced, so a later print starts one half-step back, as stock would.

## Running it (owner only, and only with the owner's go-ahead)

    .venv/bin/python tools/ramlaunch.py printer4/build/printer4.manifest.json     # broker running, camera in stock mode, paper in, battery charged
    .venv/bin/python tools/apxd.py logs       # start-up report; screen says READY
    # hold PRINT 1 s: test print + 80-line feed; then
    .venv/bin/python tools/apxd.py logs

## On the camera (2026-12-20 and 21)

- Build `0f0b4f62a0ba6701`, launched 23:59 (`logs/printer4-20261220-235924.log`, not in Git): PRINT held, **it printed**. Owner: no
  smell or smoke, the text readable but mirrored left to right. The image: 48 lines printed and 80 fed, 3072 pulses, 517.7 ms of
  strobe, longest 200 us, at most 12.56 ms per line, 20.0 ms per printed line, PB6 on 2.03 s, thermistor 812-815 during the print and
  807-808 just after with the supply off, paper 0 throughout. PA9 high = heat is therefore confirmed.
- The mirror: `gen_pattern.py` now reverses the pattern across the dots (dot k gets what was drawn at dot 383 - k), nothing else
  changed. Build `689383b734e87531`, the 16 emulator runs again all "problems: none", launched 00:03 (`logs/printer4-mirror-*.log`):
  printed, same figures (thermistor 810-813, 806 after). Owner: "HELLO printed perfectly".
- Both runs end with "pins that must end as found: CHANGED" and 0 unexplained register differences; the rows seen on page 1 show no
  guarded pin moved, so it is most likely PA6's input level bit (as in printer1). Page 2 (UP) was not fetched to confirm.
