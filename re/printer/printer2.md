# printer2: head supply on for a few milliseconds, strobe low, no motor

*Notes of an intermediate test image, kept for its measurements. Its code (`printer2/`) was removed on 2026-12-23; it is in Git up to
commit `686abc0`. Paths and commands below are those of that time.*

A RAM image for the Vision Print Camera 211646, step 2 of the printer work after [printer1](printer1.md). When the owner
holds PRINT for 1 s it switches the print head supply PB6 on for about a millisecond and a half, with the strobe PA9 held low and the
motor untouched, reads the paper sensor PA7 and the thermistor PA6 as the stock print job does, and switches PB6 off again.
**Built and run in the emulator only (2026-12-20). It has never run on the camera.** No flash, SD, I2C, camera or printer driver is
linked. Same SDK base, start-up, screen and report pages as printer1.

Stock addresses are RAM addresses in `re/stock-211646.dis` (flash offset = RAM - 0x01ffde00); `sh re/printer/dis.sh START END` prints the
instructions. Labels used below: **stock** = read from the disassembly at the address given; **SDK** = read from
[appotech-sdk](https://github.com/jonathanperret/appotech-sdk/tree/vision-211646) sources; **inference** = not read anywhere, reasoned.

## Files

| File | What |
|---|---|
| `printer_stock.c`, `printer_stock.h` | Every register write of the experiment, one stock address each; the window and its limits |
| `main.c` | Start-up as printer1, PRINT-hold trigger, screen, report pages, idle loop. No register write |
| `stock_loops.S` | printer1's copies of the stock busy loops (`delay20` is used for the stock waits) |
| `stubs.c`, `font.inc`, `printer2.ld`, `Makefile` | As printer1 |
| `check_writes.py`, `check_disasm.py`, `run_emu_checks.sh` | The checks below (printer1's, extended for PB6 and PA7) |

Build: `cd printer2 && PATH=$PWD/../.venv/bin:$PATH make` gives `build/printer2.elf` and `build/printer2.manifest.json`.

## The stock print job (stock 0x0204ae8c, gray mode; the binary job 0x0204b054 starts the same way)

Its caller (0x0204bc00..) first turns the I2C controller off (0x0204bd14 -> 0x02033304 -> 0x0202b648: `9094 &= ~0x80`) and masks 13
interrupt sources (0x0204bd34 -> 0x02049fe0(0)). Then the job:

| Stock | Operation |
|---|---|
| 0x0204aee0 | `gpio_configure(0, 128, 1, 0)`: PA7 input, no pull |
| 0x0204aef4 | `gpio_write(1, 64, 1)`: **PB6 high** (only its level; its direction was set at boot) |
| 0x0204af00 | `delay20(50)` |
| 0x0204af14..0x0204af48 | PD15 and PD13 configured as outputs and written low |
| 0x0204af50 | `delay20(500)` |
| 0x0204af54 | paper = `gpio_read(0, 128)` (0x02049aec -> 0x020284e4: `(0x8000 & 0x80) != 0`); 1 -> return 8 (no paper) |
| 0x0204af68 | thermistor 0x02049a48 (PA6 input pull-up, one ADC channel 1 conversion); band 8 -> return 9 |
| 0x0204af78 | battery level from RAM byte 0x02083d25 (nothing measured); 1 -> return 11 |
| 0x0204af8c.. | print, feed |
| 0x0204afe4 | every exit: 0x0204a454(0) = motor phases PD0 PE10 PA3 PE11 low (0x0204a468..0x0204a4a4), then `gpio_write(1, 64, 0)` PB6 low (0x0204a4d0); again `gpio_write(1, 64, 0)` at 0x0204b008 |

At boot (stock 0x0204a9dc) the init makes PB6 an output, low, **then high for `delay20(500)`**, then low (0x0204a9f8..0x0204aa58),
makes the four motor phases outputs, low, PB5 an output, high, PA9 an output, low, then high (0x0204ab54). So every stock boot pulses
the supply for about as long as this image keeps it on.

## What the image does

1. **Snapshot "found"**, start-up (UART on PA7, USB debug, keys, screen), **snapshot "after start-up"** (as printer1).
2. **PB6 reads high** (now or in "found"): ABORT. Nothing on the printer side is written, ever; PRINT does nothing.
3. **PA9 low**: printer1's sequence (strobe-off of the strobe routine 0x02049a30, then the boot init's `gpio_configure(0, 512, 0, 0)`
   0x0204ab20 and `gpio_write(0, 512, 0)` 0x0204ab30; the stock init's following write of PA9 high is not reproduced).
4. **Conditions** (`pst_check`, reads only): PB6 an output reading low, no force-high, pull-up or function bit (0x8100/0x8140); PA9
   the same; each motor phase PD0, PE10, PA3, PE11 an output reading low, no force-high or function bit. These are the states the stock
   init leaves (stock 0x0204a9f8..0x0204ab30), PA9 excepted. If one fails, the screen says NOT READY and every PRINT is refused
   without any write. The image writes no direction of PB6 or of a phase: it only refuses.
5. Screen: what a press will do. **PRINT held 1 s** (released since the last run, and at least 5 s after the end of the last run;
   a press that comes too early is ignored and must be released) runs the window once:
   1. checks again (as 4); refuse = nothing written;
   2. PA6 input with pull-up (stock 0x02049a48..0x02049a64), 8 thermistor readings with the supply **off**;
   3. PA7 input, no pull (stock 0x0204aee0). **The UART stops here** (PA7 is its TX); nothing is printed until step 9;
      PA7 read once with the supply off;
   4. checks again; then the watchdog is set to selector 4, manual mode (SDK `apx_watchdog_start`; fed by that call, not again until
      PB6 is low);
   5. **PB6 high** (0x8004 |= 0x40, stock 0x0204aef4);
   6. `delay20(50)`, `delay20(500)` (stock 0x0204af00, 0x0204af50) with the stock loop's own copy;
   7. 8 times: PA7 (stock 0x02049aec) and one thermistor conversion (stock 0x02049a68, through the SDK's ADC driver as printer1),
      each wait bounded by the window deadline and a pass count; the loop stops at the deadline;
   8. snapshot "during"; **PB6 low** twice (stock 0x0204a4d0, 0x0204b008); read back; watchdog back to selector 5, automatic (the SDK
      runtime's own setting); PA7 read once more;
   9. PA7 put back as found before the run (all eight configuration registers, bit 7), 8 thermistor readings with the supply off
      again, PA6 put back, snapshot "after".
6. Report: screen summary; log pages (registers page, then results page so that the results stay whole in the SDK's 4096-byte log
   ring). Any key but POWER and PRINT prints the other page; POWER held 3 s powers off (as printer1).

### Limits on the supply-on window

- Software: `PST_WINDOW_CAP_MS` = 100 ms (`printer_stock.h`, `_Static_assert` <= 500). Every wait inside the window
  is bounded by that deadline (reference counter 0x9804) and by a pass count, the number of readings is a compile-time constant (8),
  and PB6 low follows the loop unconditionally. Expected length: `delay20(550)` (0.69 ms at the vendor's nominal 1.25 us/unit; printer1
  measures the real figure) plus 8 conversions of at least two 30.5 us ticks each: about 1.3 ms. Emulator: 1.254 ms every time.
- Hardware backstop: watchdog selector 4 without feeding. The SDK's watchdog.h gives 0.46 s for selector 4, measured on another
  board (**unverified here**). A CPU exception in the window ends in the SDK's `apx_watchdog_reset` (exception.c) at once. Either
  reset returns the camera to the BootROM and stock firmware (inference: a reset leaves PB6 to the stock boot, which drives it low
  after its own pulse).
- Interrupts stay off in this image (as printer1); the display is idle and USB is not polled during the window.

### Deviations from the stock sequence

1. PA9 is a **low output** before PB6 rises. Stock raises PB6 with PA9 still high after a fresh boot (0x0204ab54, then 0x0204aef4).
2. PD13 and PD15 are **not** made low outputs (stock 0x0204af14..0x0204af48) and the I2C controller is not turned off (0x0204bd14).
   They stay as found: in sensorid's camera read (bank D `800c = f8f6`, `804c = dbfc`), PD13 an output high, PD15 an input with
   pull-up; I2C `9094` is reported. Nothing in this image drives the I2C controller (no driver linked), so no edge reaches the head's
   clock or data line (inference from the link map and the trace).
3. The four motor phases are **not** written low at the end (stock 0x0204a468..0x0204a4a4); the image never writes them, and refuses
   to run unless they are found low outputs.
4. PA6 is set up before the window (to read the thermistor with the supply off too) instead of inside it; one setup for all reads
   instead of one per read.
5. 8 paper and 8 thermistor readings instead of one each; the ADC goes through the SDK's driver (one 30 us tick of settling before the
   start and before the result; stock has none).
6. PA7 and PA6 are put back as they were found (stock leaves PA7 to its LED ioctl at 0x0204b01c and PA6 as the read left it).
7. No interrupt masking (none are enabled here) and no battery level (the stock job only reads a RAM byte).
8. Watchdog selector 4 in manual mode during the window (stock does nothing with the watchdog there).

## Risks (inference unless marked)

- **Strobe and heating**: per stock, PA9 high is the heat pulse (strobe routine 0x02049a00: PA9 high, `delay20(count)`, PA9 low,
  with count from temperature and battery). With PA9 a low output, no stock path heats. If the polarity were the other way round, the
  stock firmware would heat between every strobe, which its count formulas make implausible. Not measured.
- **Latch and data**: whatever the shift register and latch hold when the head logic is powered, the stock code only heats through
  PA9. The image clocks nothing: PD13 and PD15 are not written and no I2C transfer is started; PB5 (latch) stays as found (stock
  idle: high output). If the head had a design where latched dots draw current without the strobe, the stock boot pulse (PB6 high for
  `delay20(500)` with an unknown latch) would do the same every power-on.
- **Motor**: if PB6 also feeds the motor driver, a phase left high would energise a coil; the image refuses unless all four phases
  are low outputs. A floating phase input is excluded the same way (inputs refused).
- **What the pin registers read**: an output's level bit is the latch written, not the pad (inference); "PA9 reads low" proves the
  register, not the wire. Stock relies on the same reads.
- **PA7**: it is the UART TX and the status LED. During the window it is an input without pull, the UART is silent, and whatever is
  in the UART's transmit register when the pin is handed over may be cut (the image flushes its queue before). Whether `0x8100` bit 7
  alone hands the pin from the UART to the GPIO is from the SDK UART driver's use of it (uart.c line 24), not verified on the camera.
  The paper reading is meaningful only if the sensor is powered by PB6 (stock_model.py; not verified).
- **Thermistor with the supply on vs off**: if PB6 also powers the thermistor's divider, readings may differ; that is one thing the
  run shows.
- **Repeat**: at most once every 5 s, unlimited count. The duty is about 1.3 ms in 5 s.
- **Debug link**: as in every SDK image, a host can still write any register through the USB debug link (`dispatch`, debug.c).

## Checks (build `aad1bcd2abb16c1c`; `./run_emu_checks.sh` repeats them)

- **Emulator** (printer1's copy, `../printer1/emu-copy/vpcemu`, at the time; since 2026-12-21 `../emu` with the same bench models and the same results), PRINT held 1.3 s from 3 s unless said:
  `zero`, `stocklike` (PA9 a high output; three presses: run, too early = ignored, run again), `pa9input` (PA9 input, pulled up,
  forced high), `short` (a 0.5 s press does nothing, then a run), `poweroff` (a run, two report pages, POWER held 4.5 s: the SDK's
  power-off): each window 1.254 ms, PA9 ends a low output, PB6 low, `0 unexplained`, fixed pins unchanged.
  `pb6high`: ABORT, **no write from printer_stock.c at all**. `motorhigh` (PD0 high): refused, PB6 never written. `ones` (PB6 an
  input with force-high): refused, PB6 never written.
- **writes-report.txt**: 172 registers, `problems: none`. PB6 changed only by `pst_window` in 0x8004; windows per run listed with
  their emulated length; PA9's bit never rises in 0x8000/0x8080/0x81c0; PA6 changed only by printer_stock.c, PA7 only by
  printer_stock.c and the SDK's UART; PA3 PB0 PB1 PB5 PD0 PD13 PD15 PE10 PE11 PE15 never change in any pin register, by anyone.
- **disasm-report.txt**: `problems: none`. printer_stock.c: constant targets only, bank A and 0x8004 only, one bit per write in the
  allowed direction; exactly one write site in the whole image sets PB6 (in `pst_window`); main.c, stubs.c, stock_loops.S: no
  `l.mtspr`; both stock loops byte-identical to stock 0x020499c0 and 0x020272d8. Same limit as printer1: 16 SDK sites with a computed
  target, all the DOOM image's code.
- `.venv/bin/python tools/ramlaunch.py printer2/build/printer2.manifest.json --dry-run`: plan printed, no USB.

## Not verified

Anything on the real camera: the pin states at launch (only sensorid's read of banks B and D), the watchdog timeout, the real length
of `delay20`, the UART-to-GPIO hand-over on PA7, what PB6 powers, the paper sensor's level with and without paper.

## Running it (owner only, and only with the owner's go-ahead)

    .venv/bin/python tools/ramlaunch.py printer2/build/printer2.manifest.json     # broker running, camera in stock mode
    .venv/bin/python tools/apxd.py logs       # start-up report; screen says READY or NOT READY
    # hold PRINT 1 s: one window; then
    .venv/bin/python tools/apxd.py logs       # results page whole, end of the registers page
