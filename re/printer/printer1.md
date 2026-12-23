# printer1: first, unpowered printer experiment

*Notes of an intermediate test image, kept for its measurements. Its code (`printer1/`) was removed on 2026-12-23; it is in Git up to
commit `686abc0`. Paths and commands below are those of that time.*

A RAM image for the Vision Print Camera 211646. It records the printer pins' registers as our images find
them, drives the head strobe PA9 low, reads the head thermistor, and times the stock firmware's two busy
loops. The head supply (PB6) is never switched on: the image writes nothing in banks B, D and E.
**Built and run in the emulator only (2026-12-20). It has never run on the camera.** No flash, SD, I2C,
camera or printer driver is linked (`nm build/printer1.elf`: only the empty stubs of `stubs.c`).

Stock addresses are RAM addresses in `re/stock-211646.dis` (flash offset = RAM - 0x01ffde00). The instructions behind
every step are in `stock-listing.txt` (git-ignored: it is the camera's firmware; regenerate the pieces with
[re/printer/dis.sh](dis.sh)). This CPU has no delay slots: the instructions after an `l.jal`
set up the *next* call.

## Files

| File | What |
|---|---|
| [printer_stock.c](../../c-programs/irqtests/printer_stock.c), [printer_stock.h](../../c-programs/irqtests/printer_stock.h) | Every register write of the experiment, one stock address each |
| `stock_loops.S` | The two stock busy loops, instruction for instruction |
| `main.c` | Start-up as sensorid, the experiment, the report, key and power-off loop. No register write |
| `stubs.c`, `font.inc`, `printer1.ld`, `Makefile` | As sensorid. SDK sources compiled unchanged from [appotech-sdk](../../appotech-sdk) (branch `vision-211646`) |
| `check_writes.py`, `check_disasm.py`, `compare_sensorid.py`, `run_emu_checks.sh` | The checks below |
| [../emu-rs/core/src/lab.rs](../../emu-rs/core/src/lab.rs) | The emulator's bench models used here: sensorid's plus `VPCEMU_ADC1=n` (ADC channel 1) and timer 3 (`0x9830..0x9838`, `VPCEMU_TIMER3=1`) (until 2026-12-21 a copy of the C emulator in `emu-copy/`; the checks now run in `../emu-rs`, whose bench models give the same traces, see [../emu-rs/core/src/lab.rs](../../emu-rs/core/src/lab.rs)) |
| `emu-out/` | Logs, screenshots, `writes-report.txt`, `writes-by-pc.txt`, `disasm-report.txt`, `compare-sensorid.txt` (git-ignored) |

Build: `cd printer1 && PATH=$PWD/../.venv/bin:$PATH make -j4` gives `build/printer1.elf` and
`build/printer1.manifest.json` (board `vision-211646`, entry `0x02180000`, the SDK's clock check passes).

## What it does, in order

1. **Snapshot "found"**, the first statement of `main`: 9 pin registers x banks A, B, D, E, and 23 others
   (mux `8340 8344 8348`, `8868`, ADC `9170 9174 9178`, clocks `8840..8850`, PLLs `8858..8864`, caches
   `1800 2000`, `4800`, `9800`, timer 3). Reads only. Before it only the SDK's start-up code has run: caches
   on, watchdog, PLL1 switched from the loader's pair to `1123`/`112a8800`. So the pin registers show what
   the stock firmware left *as seen after the 0xDA command and the BootROM loader*; `8858 885c 1800 2000`
   already show the SDK's values.
2. Start as sensorid: UART (TX on PA7), USB debug, keys, screen. **Snapshot "after start-up"**.
3. **If PB6 reads high (`8004` bit 6, now or in "found"): stop.** Nothing on the printer side is written.
4. **PA9 low** (table below). Read back and logged.
5. **Thermistor**: PA6 input with pull-up, one reading at once, then 20 readings 100 ms apart; min, max,
   mean, stock band. PA6's bit is then put back in the eight registers.
6. **Timing**: timer 3 started and measured against the 32768 Hz reference (3 x 1024 ticks); `delay20(n)` for
   n = 0, 100, 1000, 8000 and `delay_ms(n)` for n = 0, 1, 5, 20, five times each; slope in ns per unit;
   `delay_ms(50)` four times against the reference counter alone. Timer 3 put back.
7. PA7 as found, for the record (not valid: the paper sensor is powered by PB6). Battery level: not read.
8. **Snapshot "exit"**, table of the three snapshots, count of unexplained differences.
9. Idle: watchdog, USB debug, keys, screen served. Any key but POWER prints one report page (they alternate);
   POWER held 3 s powers off.

### PA9 low

| # | Operation | Stock |
|---|---|---|
| 1 | `8000 &= ~0x200` | strobe-off of the strobe routine, 0x02049a24..0x02049a30 |
| 2 | `8380 \|= 0x200; 8100, 8140, 8040, 81c0, 8200, 8080, 80c0 &= ~0x200` (output, no pull, no force) | boot init 0x0204ab10..0x0204ab20: `gpio_configure(0, 512, 0, 0)` = 0x0203300c -> 0x020285f8, 0x02028568, 0x0202834c, 0x020281dc, 0x02028718, 0x02028280 |
| 3 | `8000 &= ~0x200` | boot init 0x0204ab24..0x0204ab30: `gpio_write(0, 512, 0)` -> 0x020283dc |

Step 1 first is the one change of order: the stock init configures, then writes. With the level bit already
0, step 2 cannot produce a high output if PA9 is found as an input. The stock init then writes PA9 **high**
(0x0204ab48..0x0204ab54, `gpio_write(0, 512, 1)`); that is not reproduced. The only two stock writes of a 1 to
PA9 are that one and the start of a strobe (0x02049a18); every strobe ends low, so after its first print
job the stock firmware itself sits with PA9 low and the supply off, the state this image leaves.

### Thermistor (stock 0x02049a48)

| # | Operation | Stock |
|---|---|---|
| 1 | `8380 \|= 0x40; 8100, 8140 &= ~0x40; 8040 \|= 0x40; 81c0, 8200 &= ~0x40; 8080 \|= 0x40; 80c0 &= ~0x40` | 0x02049a48..0x02049a64: `gpio_configure(0, 64, 1, 1)` |
| 2 | one conversion of channel 1: gate `8840` bit 29 off, `9170 = 0x11`, `9174 = 71`, `9170 \|= 0x80`, wait bit 6, `9178 & 0x3ff` | 0x02049a68 `adc_read(1)` = 0x02032c74 -> 0x0202c11c, 0x0202c184, 0x0202c1b4, 0x0202c1d8 |
| 3 | band: `<= 404` 8, `449` 7, `499` 6, `549` 5, `599` 4, `649` 3, `699` 2, `749` 1, above 0 | 0x02049a74..0x02049ad8 |

Step 2 is done by the SDK's ADC driver (`adc.c`, the same register writes; the key ladder shares the
converter). It starts at least one 30 us tick after selecting the channel and reads at least one tick after
starting; the stock code has no settling delay and takes a single sample. Band 8 makes the stock job return
9 (0x0204af6c). By the code: the pull-up is the pad's own, so an open thermistor reads near 1023 = band 0,
the coldest band with the longest strobes (the stock code has no open-circuit test); a thermistor shorted
to ground reads near 0 = band 8, refused. The stock job reads the thermistor only **with PB6 high**, about
`delay20(550)` after switching it on (0x0204aef4..0x0204af68); this image reads it with the supply off.
Whether the reading depends on the supply is one thing the run should show.

### Timing

- Loops: stock 0x020499c0 (`delay20`: n x 20 passes) and 0x020272d8 (`delay_ms`: n x 16000 passes). A pass
  is 7 instructions: `l.lwz r3,0(r1); l.addi r4,r3,-1; l.sfnei r3,0; l.sw 0(r1),r4; l.bnf; l.nop; l.j`,
  counter in a stack slot. `stock_loops.S` has both, byte-identical (checked) and at the same
  address modulo 64.
- Stock clock, from the dump: the bootstrap sets PLL1 to `885c = 0x112a8800`, `8858 = 0x1123` when its
  32 kHz test succeeds (flash 0x1520..0x1618; otherwise `0x04650000`/`0x1163`) and `884c` low byte to 1
  (0x1658..0x166c). The application never writes `8858`/`885c`; its ADC, I2C and timer formulas use
  144000000. The SDK's 144 MHz profile is the same pair, and sensorid read `884c = 80000001` on the camera.
  Caches: stock 0x0202733c and 0x02027380 (called from 0x02027a9c/aa0) do what the SDK's `apx_caches_enable`
  does (`1808 = 0x02000000`, `1800 |= 1`; `2008 = 0`, `2000 |= 1`). Stock stack: `0x023ffffc` at flash 0x510,
  in cached RAM like ours. So no second clock configuration is measured: there is none to compare.
- Interrupts: this image runs with them off. The stock job saves and clears some enable bits of `4800`
  (0x02049fe0; 13 per stock_model.py, eleven seen here) but not all; which sources stay on while printing was **not** established. A stock strobe
  can only be longer than the loop alone.
- Timer 3: `9830 = 0x3809`, `9838 = 0xffff`, `9834 = 0`: the stock timer set-up's own format (0x020290b0:
  control = prescaler << 11 | 9, prescaler 3 or 7, reload from 144000000 / hz; timer 3 at
  0x02029158..0x02029164). Expected 1.125 MHz; the image measures it. Zeroed before each timed call.

## Registers written by the experiment

Bank A, one constant bit per write, read-modify-write: bit 9 in `8000 8040 8080 80c0 8100 8140 81c0 8200`
(cleared) and `8380` (set); bit 6 in the same except `8000` (set-up, then entry value). Timer 3
`9830 9834 9838`. Through the SDK's ADC driver: `9170`. The macros in [printer_stock.c](../../c-programs/irqtests/printer_stock.c)
do not compile for any other register or bit, and none can set bit 9 of `8000`, `8080` or `81c0`.

End state: PA9 output low; everything else as after start-up. The SDK's power-off puts PA7 back (mask 0x80).

## Checks (build `0f1e4f2a5caea2a6`; `./run_emu_checks.sh` repeats them)

- **Emulator**, four start states: `zero`; `stocklike` (PA9 a high output, bank B/D and clocks as sensorid
  read them on the camera, ADC1 = 612); `ones` (every pin register `0xffff` but PB6's level: PA9 an input,
  pulled up, forced high; ADC1 = 1023); `pb6high`. In the first three the experiment ends at 3.36 emulated
  seconds and the image is in its idle loop at 6 s; PA9 ends low; "0 unexplained"; PA6 back.
  `pb6high`: "ABORT", no write from `printer_stock.c` in the trace, PA9 unchanged.
- **Keys**: UP and DOWN print one page each; POWER held 3 s gives the SDK's power-off sequence, PA9 still low.
- **writes-report.txt** (all runs, every write with its function): 174 registers, `problems: none`. PA9's
  bit never rises in `8000`, `8080`, `81c0`; PA6 is changed by `printer_stock.c` only; PA3, PB0, PB1, PB5,
  PB6, PD0, PD13, PD15, PE10, PE11, PE15 never change in any pin register; all other writes are SDK code on
  registers and bits the DOOM image also writes.
- **disasm-report.txt** (all 248 `l.mtspr` of the image): `problems: none`. `printer_stock.c`: 35 sites, all
  constant targets, bank A only, one bit each, in the allowed direction. `main.c`, `stubs.c`,
  `stock_loops.S`: none. Every constant-target write to `8000`/`8080`/`81c0` in the image keeps PA9 as read
  or clears it. **Limit**: 16 SDK write sites have a computed target (USB endpoint registers, the display,
  `apx_buttons_shutdown`, `apx_uart_shutdown` whose source masks 0x80, and the debug link's `dispatch`, which
  writes what a host asks); the static pass cannot name their register. They are the DOOM image's code, and
  the trace shows none of them on a printer pin. The debug link can still be told by the host to write any
  register, as in every SDK image.
- **compare-sensorid.txt**: against sensorid's write list, printer1 adds `8140 81c0 8200 8380` (bank A),
  timer 3 and the `printer_stock.c` writers of `8000 8040 8080 80c0 8100`; it lacks all of sensorid's bank D,
  I2C, MCLK and `8868` writes.
- `.venv/bin/python tools/ramlaunch.py printer1/build/printer1.manifest.json --dry-run`: plan printed, no USB.

## Emulator prediction (not a measurement)

The emulator charges 1 cycle per instruction and 3 more per taken branch: a pass is 10 cycles = 69.44 ns at
144 MHz. Predicted: **1.389 us per strobe unit** (vendor nominal 1.25), `delay20(8000)` = 11.11 ms,
`delay_ms(1)` = 1.111 ms, timer 3 at 1125000 Hz. The model fits the SDK's start-up loop on the other cameras
(4 instructions and a taken branch, 48.6 ns at 144 MHz) but knows nothing of load/store or cache timing; the
real figure is what the run is for.

## [re/printer/stock_model.py](stock_model.py) against the disassembly

Checked and found right: the pin list, the boot init (PB6 pulsed high for `delay20(500)`, PA9 left high),
the strobe routine, the thermistor set-up and all eight thresholds, the paper read, the start of the gray
job, both loop constants (20 and 16000 passes). Not checked: the strobe-count formulas, motor, image path.
What it leaves out:

1. The thermistor is read only with the supply on, with no settling delay, one sample, and there is no
   open-circuit test (open = band 0 = longest strobes).
2. `ITER_NS` is the vendor's nominal figure; a pass is 7 instructions with a taken jump, so the nominal
   16000 passes per ms would need 9 cycles per pass at 144 MHz.
3. The clock and cache configuration (above), and that interrupts are only partly masked during a job.
4. The battery level the job uses is a RAM byte (0x02083d25, read at 0x0204af78), not a measurement it makes.
5. The job configures PA7 as an input without pull (0x0204aee0: `gpio_configure(0, 128, 1, 0)`).

## Not verified

- Anything on the real camera. What the pin registers hold at launch (the BootROM loader may have changed
  them; bank B and D did survive it in sensorid's run).
- That timer 3 counts as the stock formula implies and can be zeroed while running (the SDK's Silvergear
  printer driver relies on both).
- That `8380` bit 9 set and `8100`/`8140` bit 9 cleared are harmless on PA9: they are what the stock
  `gpio_configure` does to every pin, PA9 included, at each boot.
- That the thermistor reads sensibly with the supply off.
- The UART transmits on PA7 (the paper sensor's pin), as DOOM and sensorid did on the camera.
- The report is two pages of about 2.7 KB and the SDK's log ring holds 4096 bytes: after the run the ring
  has the whole results page and the end of the registers page.

## Running it (owner only)

    .venv/bin/python tools/ramlaunch.py printer1/build/printer1.manifest.json     # broker running, camera in stock mode
    .venv/bin/python tools/apxd.py logs       # results page (also summarised on the screen)
    # press any key but POWER, then `apxd.py logs` again: registers page; next press: results page again
