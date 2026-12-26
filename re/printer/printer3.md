# printer3: feed paper a few lines with the stock motor sequence, strobe low

*Notes of an intermediate test image, kept for its measurements. Its code (`printer3/`) was removed on 2026-12-23; it is in Git up to
commit `686abc0`. Paths and commands below are those of that time.*

A RAM image for the Vision Print Camera 211646, step 3 of the printer work after [printer2](printer2.md). **PRINT held
1 s** feeds 24 lines, **DOWN held 1 s** feeds 160 lines, with the stock half-step table and timing, the head supply PB6 on as the stock
print job has it, and the strobe PA9 held low. **Built and run in the emulator only (2026-12-20). It has never run on the camera.** It is
the first image that moves anything. No flash, SD, I2C, camera or printer driver is linked. Same SDK base, start-up, screen and report
pages as printer2.

Labels: **stock** = read from `re/stock-211646.dis` at the address given (`sh re/printer/dis.sh START END`); **SDK** = read from
[appotech-sdk](https://github.com/jonathanperret/appotech-sdk/tree/vision-211646); **device** = measured on the camera in an earlier step; **inference** = reasoned, not read.

## Files

| File | What |
|---|---|
| `printer_stock.c`, `printer_stock.h` | Every register write, one stock address each; the half-step table; the limits |
| `main.c` | Start-up, key handling (PRINT / DOWN held 1 s), screen, report pages. No register write |
| `stock_loops.S` | Copies of the stock busy loops: `delay20` 0x020499c0, `delay_ms` 0x020272d8, and new `delay500` 0x02049984 |
| [../emu/core/src/lab.rs](../../emu/core/src/lab.rs) | The emulator's bench models used here (until 2026-12-21 a copy of the C emulator in `emu-copy/`; the checks now run in `../emu`, whose bench models give the same traces, see [../emu/core/src/lab.rs](../../emu/core/src/lab.rs)): printer1's plus `VPCEMU_PAPER=present|none|out:T`: PA7, as an input, reads 0 only while PB6 is high and there is paper (the behaviour step 2 measured on the device) |
| `check_writes.py`, `check_disasm.py`, `run_emu_checks.sh` | printer2's checks, extended for the motor (below) |

Build: `cd printer3 && PATH=$PWD/../.venv/bin:$PATH make`; checks: `(cd ../emu && cargo build --release -p vpcemu) && ./run_emu_checks.sh`.

## The stock motor (stock unless marked)

- **Phases**: PD0 = `0x800c` bit 0, PE10 = `0x8010` bit 10, PA3 = `0x8000` bit 3, PE11 = `0x8010` bit 11 (level registers of banks D, E,
  A). Read from the supply routine 0x0204a454 (`gpio_write(3, 1, 0)` 0x0204a474, `(4, 1024, 0)` 0x0204a484, `(0, 8, 0)` 0x0204a494,
  `(4, 2048, 0)` 0x0204a4a4) and from the direct SPR writes of the step routines. The boot init 0x0204a9dc makes them low outputs.
- **Feed routine 0x0204a75c**: four half-steps per call, each = four read-modify-writes in the order PD0, PE10, PA3, PE11, then
  `delay500(50)`. A byte at RAM 0x02082e81 selects the half of an 8-entry cycle (0: entries 0-3, then set to 1 at 0x0204a8a0/0x0204a9bc;
  1: entries 4-7, then 0 at 0x0204a9b4). Table (PD0 PE10 PA3 PE11): 0 `1010` (0x0204a794..), 1 `0010` (0x0204a7d8..), 2 `0110`
  (0x0204a81c..), 3 `0100` (0x0204a85c..), 4 `0101` (0x0204a8a8..), 5 `0001` (0x0204a8ec..), 6 `1001` (0x0204a930..), 7 `1000`
  (0x0204a970..). Standard 8-entry half-stepping of a two-coil stepper (inference: PD0/PE10 one coil, PA3/PE11 the other).
- **Print-loop routine 0x0204a4e8**: one half-step at passes 0, 16, 32, 48 of each line (argument = pass + 32 x half-line, 0x0204ad04),
  `delay500(20)` each, own cycle byte 0x02082e82, **same table, same order**. So 4 half-steps per line, confirmed (the model's figure).
- **Direction**: no other order exists in the driver; the job feeds with it after printing (below), so this order moves paper out
  (inference; a wrong-way motor would also be wrong for stock).
- **Timing**: `delay500(n)` = n x 500 passes of the stock loop (0x02049984; the same loop body as `delay20` and `delay_ms`). Nominal
  31.25 us per unit; the device measured the same loop at 1.333x nominal (printer1), so about 41.7 us (inference that delay500 scales
  the same). Feed: half-step every 50 units (2.08 ms on the camera), after every four a further `delay500(120)` with the last phase
  held (5.0 ms): 320 units = 13.3 ms per line (10 ms nominal). **No ramp, no acceleration**: the first half-step of a feed comes at full
  rate. **Holds**: the last phase stays energised during each `delay500(120)` and until the job's exit path.
- **Job 0x0204ae8c**: PA7 input (0x0204aee0), **PB6 high** (0x0204aef4), `delay20(50)`, PD15/PD13 low outputs, `delay20(500)`, paper
  (0x0204af54; 1 -> return 8), thermistor (0x0204af68; band 8 -> return 9), battery byte (0x0204af78), then `0x0204a454(1)` (0x0204af8c):
  phases low, PB6 high, `delay500(20)`; print (0x0204afa8); **feed 40 x {0x0204a75c, delay500(120), 0x0204a75c, delay500(120)}**
  = 80 lines, 320 half-steps (0x0204afb8..0x0204afe0), no paper check and no watchdog feed in that loop (about 1.07 s on the camera);
  every exit 0x0204afe4: `0x0204a454(0)` = phases low, then PB6 low (0x0204a4d0), and PB6 low again (0x0204b008).
- **PB6 during motion**: always high: every caller of 0x0204a75c / 0x0204a4e8 runs after 0x0204a454(1) and before 0x0204a454(0)
  (0x0204af8c..0x0204afe8; binary job 0x0204b1e4..0x0204b3a4; third variant 0x0204b60c..0x0204b774, dead code). Whether the motor
  driver draws from PB6's rail or from the battery directly is **not knowable from the dump**; stock never steps with PB6 low.
- **Watchdog**: the print loop feeds it once per half-line (0x0204ae18 -> 0x02027f48: `880c = 0x50006` if enabled); the feed loop does not.
- The cycle bytes 0x02082e81/82 lie above the loaded application (0x02000000 + 994 x 512 = 0x0207c400), so they are zero after boot
  (inference: zeroed memory); a stock feed is always 80 lines (an even number of calls), so it ends on entry 7 and the next starts on 0.

## What the image does

1. Snapshot "found", start-up, snapshot "after start-up" (as printer2). **PB6 reads high: ABORT**, nothing on the printer side written.
2. PA9 driven low (printer1's stock steps). `pst_check` (reads only): PB6, PA9 and the four phases each a low output without force-high
   or function bit; else NOT READY and every press is refused without a write.
3. **PRINT or DOWN held 1 s** (released since the last press, at least 5 s after its end) runs `pst_feed(24 or 160)`:
   1. check again; PA6 set up, 4 thermistor readings (supply off); PA7 input as stock (0x0204aee0; the UART stops); PA7 read; check again;
   2. watchdog selector 4, manual (SDK), fed now; **PB6 high** (one write site, 0x0204aef4); `delay20(50)`, `delay20(500)`;
   3. PA7 read: 1 -> refused "no paper" (stock 0x0204af60); thermistor read: band 8 or a failed read -> refused "too hot" (0x0204af70);
   4. phases low (0x0204a454's first part), `delay500(20)` (0x0204a4c4);
   5. per line, at most 200 and while less than 3000 ms of motion and 3300 ms of supply have passed: four half-steps from the table with
      `delay500(50)` after each (0x0204a75c), `delay500(120)` (0x0204afc8), watchdog fed, PA7 read: 1 -> stop "paper ran out";
   6. PA7 read, snapshot "end" (last phase still held), **phases low** (0x0204a454(0)), **PB6 low** twice, watchdog back to selector 5
      automatic, PA7 read; every path from 2 on goes through this step;
   7. PA7 and PA6 put back, 4 thermistor readings, snapshot "after". The cycle position is kept for the next press, as stock keeps its byte.
4. Report: screen (outcome, lines/asked, half-steps, motion ms, paper, thermistor, phases now); log results page (per press: lines,
   half-steps, motion and supply times, per-line time, paper before/settle/each line/end/after, thermistor before/on/after, phases at the
   end and after the off write, PB6 read back, watchdog register) and registers page (pin registers found/start/before/end/after). UP,
   BACK, M or SHUTTER prints the other page; POWER held 3 s powers off.

### Hard limits (printer_stock.h, each with a `_Static_assert`)

24 and 160 lines per key, at most `PST_LINES_MAX` 200 per press (clamped in code); motion cap 3000 ms (no line starts after it; overrun at
most one line, 13 ms); supply cap 3300 ms (checked with it); 5 s between presses; all phases low and PB6 low on every path once PB6 is up;
a compile-time check that 160 lines at 42 us/unit (2.15 s) fit under the motion cap.

**Watchdog**: selector 4 (0.46 s per the SDK's figure for another board, **unverified here**), manual, fed once per line (every 13 ms;
35x margin) and never after PB6 is low. Chosen over an unfed longer selector (6 = 7.3 s) so that a hang with a coil energised ends in
under half a second; the loop's length is bounded separately by the line count and the two deadlines. A CPU exception goes to the SDK's
immediate watchdog reset (exception.c). What a reset does to the pins is **not known**: inference, the chip's reset values (direction
probably input) until the BootROM and the stock boot init 0x0204a9dc make the phases low outputs and pulse PB6.

### Deviations from stock

1. PA9 is a low output before PB6 rises (stock leaves it high, 0x0204ab54).
2. PD13/PD15 not made low outputs (0x0204af14..0x0204af48), I2C controller not turned off (0x0204bd14), interrupts not masked (none
   enabled), no battery check (0x0204af78).
3. No printing: the stock prints between 0x0204a454(1) and the feed; here the feed follows directly. Feed lengths 24/160 lines instead
   of 80.
4. The stock's second `gpio_write(1, 64, 1)` inside 0x0204a454(1) (0x0204a4bc) is not repeated: PB6 is already high; it keeps one PB6 set site.
5. PA7 read after every line and the feed stopped at the first 1 (stock's feed loop does not look; its print loop does every half-line).
6. Watchdog selector 4 manual, fed per line (stock: whatever the runtime set, not fed in the feed loop).
7. After the last line the phase is held about 2 ms longer than stock's `delay500(120)` (a paper read and a register snapshot before the
   phases-off write; emulator: 5.9 ms hold vs 4.1 ms for the delay alone).
8. Thermistor read with the supply off before and after, through the SDK's ADC driver; PA6 and PA7 put back as found (as printer2).
9. On the first press the cycle starts at entry 0 from all phases off, as stock after boot (inference); later presses continue the cycle.

## Risks (inference unless marked)

- **Direction**: if the table order fed paper inwards, so would stock; the order is the only one in the driver. Not seen on the device.
- **Missed steps / no ramp**: stock starts at full rate; if the motor or battery is weak, steps may be missed (paper moves less, buzzing).
- **Stall current / heating**: coils are energised only during a feed (at most 3 s), the last phase held for about 7 ms, then all low.
  Stock holds coils energised through a whole print (much longer). A jam would stall with current flowing for at most the 3 s cap.
- **Paper jam / no paper**: refused without paper; per-line check stops a feed when paper runs out. A jam is not detected.
- **Battery current**: whether the motor runs from PB6's rail or directly from the battery is unknown; peak current is unknown. A long
  feed on a low battery could brown out the camera (the stock has a battery level check this image does not reproduce).
- **Crash mid-feed with a phase on**: watchdog selector 4 resets within about 0.46 s (unverified); the pin state between reset and the
  stock init is unknown.
- **Level register write-back**: the PA3 phase writes are read-modify-writes of 0x8000, which write PA6's and PA7's bits back as read
  (their pad levels while inputs), exactly as the stock routine does. PA7 is given back to the UART's function afterwards; PA6 was found
  an input with function bit set (device, printer2 log).
- **Debug link**: as in every SDK image, a host can still write any register through the USB debug link.

## Checks (build `c690e1b33dd36c8f`; `./run_emu_checks.sh` repeats them)

- **Emulator runs** (`emu-out/`, 12 runs): `zero`, `stocklike` (PRINT 24 lines; DOWN 2.6 s later ignored by the 5 s rule; DOWN 160 lines;
  PRINT 24), `pa9input`, `short` (0.5 s press does nothing, then DOWN), `poweroff`: fed as asked, PB6 low and phases `0000` at the end.
  `nopaper` (two presses): PB6 up for 0.77 ms each, refused, no half-step. `paperout` (paper ends at 4.5 s): stopped after 41 lines.
  `hot` (ADC 400, band 8): refused after the paper read, no half-step. `pb6high`: ABORT, no write from printer_stock.c. `motorhigh`
  (PD0 high), `motorhighE` (PE11 high), `ones`: refused, PB6 never written.
- **writes-report.txt**: `problems: none`. PB6 changed only by `pst_feed` in 0x8004; motor bits changed only by `motor_half_step` and
  `motor_all_off`, only in 0x8000/0x800c/0x8010; never raised while PB6 is low; all low before every PB6 fall; PA9's bit never rises;
  PB0 PB1 PB5 PD13 PD15 PE15 never change.
- **phase-trace.txt**: every phase change with its time: each half-step is 4 writes and the next table entry, forward, starting at entry 0
  and continuing across presses; emulated intervals 1.737 ms within a line and 5.904 ms between lines, ratio 3.40 = stock (50+120)/50.
  Emulated per line 11.1 ms (the emulator runs the loop at 1.11x nominal; the camera at 1.333x, so about 13.3 ms). 160 lines: 1.78 s
  emulated, about 2.15 s expected on the camera.
- **disasm-report.txt**: `problems: none`. Exactly one PB6 set site (`pst_feed`); phase write sites exactly: `motor_half_step` one per
  phase (set or clear: the compiler joins the two macros on one `l.mtspr`), `motor_all_off` one clear per phase, both in the stock order
  PD0 PE10 PA3 PE11; no other code changes a phase bit; main.c, stubs.c, stock_loops.S have no `l.mtspr`; the three loops byte-identical
  to stock and at the stock address modulo 64.
- **Checker fix**: printer2's `check_disasm.py` data-flow pass could reach a join point before a later jump made it a block start, and then
  kept only the jump's state; here it reported a shared phase write as "clears" where it may set. printer3's copy marks every jump target
  as a block start first. (printer2's copy is unchanged.)
- `.venv/bin/python tools/ramlaunch.py printer3/build/printer3.manifest.json --dry-run`: plan printed, no USB.

## Not verified

Anything on the camera: direction, whether steps are missed, motor current and its rail, the real step period (delay500 assumed to scale
like the other loops), lines per mm (8 assumed: 24 lines about 3 mm, 160 about 20 mm), the watchdog timeout, the pin state after a reset.

## Running it (owner only, and only with the owner's go-ahead)

    .venv/bin/python tools/ramlaunch.py printer3/build/printer3.manifest.json     # broker running, camera in stock mode, paper in
    .venv/bin/python tools/apxd.py logs       # start-up report; screen says READY or NOT READY
    # hold PRINT 1 s: 24 lines; wait 5 s; hold DOWN 1 s: 160 lines; then
    .venv/bin/python tools/apxd.py logs
