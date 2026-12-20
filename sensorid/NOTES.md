# sensorid: read the two image sensors' ID registers

A RAM image for the Vision Print Camera 211646. It wakes each of the two sensors in turn with the stock
firmware's own sequence, reads the ID register of each of the four stock profiles over I2C, reports on the
screen and in the debug log, and puts the registers back. **Built and run in the emulator only (2026-12-20).
It has never run on the camera.** Nothing in it writes the flash: no SPI, SD, FAT, camera or printer code is
linked (`nm build/sensorid.elf`: only the empty stubs of [stubs.c](stubs.c)).

Stock addresses are RAM addresses in [re/mine.dis](../re/mine.dis). The instructions behind every step are
quoted in [stock-listing.txt](stock-listing.txt), cut from that disassembly by address range (this CPU has no
delay slots: the instructions after an `l.jal` set up the *next* call).

## Files

| File | What |
|---|---|
| [sensor_stock.c](sensor_stock.c), [sensor_stock.h](sensor_stock.h) | The sensor-side operations, one stock address per write |
| [main.c](main.c) | Start-up as DOOM, the experiment, the report, key and power-off loop |
| [stubs.c](stubs.c) | Empty SPI-boot and battery hooks, so `spi.c`, `spi_boot.c`, `battery.c` are not built |
| [font.inc](font.inc), [sensorid.ld](sensorid.ld), [Makefile](Makefile) | Font (from the DOOM port), link script, build. SDK sources are compiled from where they are, unchanged |
| [check_writes.py](check_writes.py), [check_disasm.py](check_disasm.py), [run_emu_checks.sh](run_emu_checks.sh) | The checks below |
| [../emu-rs/core/src/lab.rs](../emu-rs/core/src/lab.rs) | Bench models of the Rust emulator this folder's checks use: a register-write trace (`VPCEMU_WTRACE`), start values (`VPCEMU_SPR`) and an invented I2C device (`VPCEMU_I2C`) (until 2026-12-21 a copy of the C emulator in `emu-copy/`; the checks now run in `../emu-rs`, whose bench models give the same traces, see [../emu-rs/core/src/lab.rs](../emu-rs/core/src/lab.rs)) |
| [emu-out/](emu-out/) | Logs, screenshots, [writes-report.txt](emu-out/writes-report.txt), [writes-by-pc.txt](emu-out/writes-by-pc.txt), [disasm-report.txt](emu-out/disasm-report.txt) |
| [../tools/ramlaunch.py](../tools/ramlaunch.py) | Launcher: doomlaunch's own `load_manifest` and `main`, with `--no-wad` |

Build: `cd sensorid && PATH=$PWD/../.venv/bin:$PATH make` gives `build/sensorid.elf` and
`build/sensorid.manifest.json` (board `vision-211646`, entry `0x02180000`, the SDK's clock check passes).

## What it does, in order

1. Start as DOOM: clock 144 MHz, watchdog, UART (TX on PA7, as DOOM), USB debug, key ladder, screen.
2. Read the 21 registers of the table below ("entry").
3. **If PB6 reads high (`8004` bit 6), stop here**: nothing on the sensor side is written.
4. Sensor index 0, then index 1:
   1. select (below), 2. bus set-up (below), 3. four ID reads, 4. three address-only probes (not stock).
5. Put back the entry value of every bit written (`stk_restore`), then drive PD1 high (sensor 0 in
   power-down; `SENSORID_PD1_HIGH_AT_EXIT`, default 1). Read the registers again ("exit") and print both.
6. Idle: watchdog fed, USB debug served, any key but POWER prints the report again, POWER held 3 s powers off.

### Select, index 0 (stock 0x02049110..0x02049178)

| # | Operation | Stock |
|---|---|---|
| 1 | `8868 = (8868 & ~0xf80) \| 20<<7 \| 0x1000` | 0x0204911c `l.jal 0x20275f0` with r3=1, r4=20, r5=1; body 0x02027654..70, write 0x020276f0 |
| 2 | 50 ms | 0x02049124 |
| 3 | PD1 output, no pull: `838c\|=2; 810c&=~2; 814c&=~2; 804c&=~2; 81cc&=~2; 820c&=~2; 808c&=~2; 80cc&=~2` | 0x02049138 `l.jal 0x203300c` (3, 2, 0, 0) |
| 4 | PD1 low: `800c &= ~2` | 0x02049148 `l.jal 0x2033238` (3, 2, 0) |
| 5 | 50 ms | 0x02049150 |
| 6 | PD1 high | 0x02049160 (3, 2, 1) |
| 7 | 20 ms | 0x02049168 |
| 8 | PD1 low | 0x02049178 (3, 2, 0) |

### Select, index 1 (stock 0x020490a0..0x02049108)

| # | Operation | Stock |
|---|---|---|
| 1 | PD1 output, no pull (as above) | 0x020490b0 |
| 2 | PD1 high | 0x020490c0 |
| 3 | 50 ms | 0x020490c8 |
| 4 | `8868 &= ~0x1000` | 0x020490d8 (1, 20, 0); body 0x02027678, write 0x0202771c |
| 5 | 50 ms | 0x020490e0 |
| 6 | `8868 = (8868 & ~0xf80) \| 20<<7 \| 0x1000` | 0x020490f0 (1, 20, 1) |
| 7 | 20 ms | 0x020490f8 |
| 8 | `8868 &= ~0x1000` | 0x02049108 |

### Bus set-up, both (stock 0x0204917c..0x0204919c)

| # | Operation | Stock |
|---|---|---|
| 1 | 50 ms | 0x02049184 |
| 2 | `8348` bits 11:10 = 2 (MCLK on PD10) | 0x0202f3b8 `l.jal 0x2027f98` (15, 2); body 0x02028168, write 0x020281c8 |
| 3 | `804c &= ~0x400` (PD10 output) | 0x0202f3c8 |
| 4 | `804c \|= 0x5bfc` (PD2..9, 11, 12, 14 inputs) | 0x0202f3d8 |
| 5 | `810c \|= 0x5ffc` | 0x0202f3e8 |
| 6 | `8850` bit 26 cleared, then set | 0x0202f440..64 (called from 0x02049198 with 16000000 = `0xf42400` through 0x02032cd0) |
| 7 | `8348` bits 11:10 = 2 again; `810c \|= 0x400`; `804c &= ~0x400` | 0x0202f46c, 0x0202f47c, 0x0202f48c |
| 8 | `8848 &= ~0x20` | 0x0202f498..a4 |
| 9 | `884c &= ~0x1f00`, then `884c \|= 17<<8` (288 MHz / 16 MHz - 1) | 0x0202f4ac..d4 |
| 10 | `8348` bits 2:0 = 3 (I2C on PD13/PD15) | 0x0202b5a4 `l.jal 0x2027f98` (18, 3); body 0x020281b0 |
| 11 | `838c \|= 0xa000; 810c \|= 0xa000; 800c \|= 0xa000` | 0x0202b5b4, c4, d4 |
| 12 | `804c &= ~0x2000` (PD13 output); `804c \|= 0x8000` (PD15 input) | 0x0202b5e4, f4 |
| 13 | `808c \|= 0xa000; 80cc &= ~0xa000` (pull-ups) | 0x0202b604 |
| 14 | `9090 = 143` (144 MHz / (5 x 200000) - 1) | 0x0202b608..20 |
| 15 | `9094 \|= 0x80` | 0x0202b624..30 |
| 16 | STOP: `90a0 = 0x40`, wait `90a4` bit 0, `90a0 \|= 1` | 0x020332f0 `l.jal 0x202b6a8` |

### ID read, per profile (stock probe loop 0x02049230.., read 0x02047be0 -> 0x02033538)

Profiles in stock order (flash 0x7ec94, 72 bytes each, bytes +64..+71): id `3a` at `dc`/`dd` register `fc`;
`35` at `78`/`79` register `f1`; `20` at `dc`/`dd` register `fc`; `39` at `42`/`43` register `01`.

| # | Operation | Stock |
|---|---|---|
| 1 | 20 ms | 0x02049314 |
| 2 | START: `90a0 = 0x80` | 0x0203358c -> 0x0202b68c |
| 3 | send write address: `909c = byte; 90a0 \|= 0x10`; wait `90a4` bit 0; `90a0 \|= 1`; ack = not `90a4` bit 7 | 0x02033594 -> 0x0202b734, 0x02033598 -> 0x0202b6e8 |
| 4 | send ID register number | 0x020335a0, a4 |
| 5 | STOP | 0x020335a8 |
| 6 | START, send write address \| 1 | 0x020335ac, 0x020335b0..b8 |
| 7 | receive: `90a0 \|= 0x28`; wait; `90a0 \|= 1`; value = `9098` | 0x020335c4 -> 0x0202b784 |
| 8 | STOP | 0x020335dc |

No page-select write is made: the only one in the stock loop (0x02049254..0x02049298, register `fc` = `16`)
is for a profile with id `c0`, address `62`, ID register 0, and no record of this flash has those. (The SDK's
Silvergear code writes `fd = 0` before reading id `39`; this firmware does not, so neither does the image.)

Differences from stock, all deliberate: the delays use the SDK timer (never shorter than asked; the stock
delay is a busy loop); every wait on `90a4` gives up after about 3 ms and ends the transaction with a STOP
(stock waits for ever); the result of each phase is logged (stock ignores the acknowledge bits); on a match the
image does **not** go on to the stock's next steps (`8868` selector 0, MCLK change, register table).

### Printer state (the bus pins are also the print head's clock and data)

- Boot: printer init 0x0204a9dc configures PB6 as output and writes it low (0x0204aa48, 0x0204aa58:
  `gpio_write(1, 64, 0)`).
- Each of the three callers of the print job 0x0204ae8c (0x0204bd60, 0x0204be8c, 0x0204bf90) calls the
  I2C-off routine first (`l.jal 0x2033304` at 0x0204bd14, 0x0204be58, 0x0204bf54) and the I2C init after
  (0x0204bd68, 0x0204be94, 0x0204bf94). Taking the first: I2C off (0x0204bd14), PB6 raised inside the job
  (0x0204aef4, `gpio_write(1, 64, 1)`), lowers it again (0x0204b008, `gpio_write(1, 64, 0)`), and re-runs the sensor I2C init after
  (0x0204bd68 `l.jal 0x20332d8`).

So the stock firmware runs the sensor I2C only with PB6 low, which is the state this image requires (it
checks, and never writes bank B on the sensor side).

## Registers

Written on the sensor side, and nothing else: `8868` (bits 12:7), `8348` (bits 11:10, 2:0), `8850` (bit 26),
`8848` (bit 5), `884c` (bits 12:8), `9090`, `9094` (bit 7), `909c`, `90a0`, and bank D: `800c`, `808c`, `80cc`,
`838c` (bits 1, 13, 15), `804c`, `810c` (bits 1..15), `814c`, `81cc`, `820c` (bit 1). Read only: `90a4`, `9098`,
`8004`, `8044`. Bank D bit 0 (PD0, a motor phase) is never written with anything but what was just read:
`pin_set`, `pin_clear` and `restore_pins` in [sensor_stock.c](sensor_stock.c) refuse at compile time any
register outside bank D and any mask outside `0xfffe`.

End state: every written bit back at its entry value, except `90a0`/`909c` (command and data registers) and
PD1, left as a high output. The I2C controller, its pin mux and MCLK are left **as found**, not switched off
(the stock firmware keeps them on; the loader-entry snapshot of the real camera had `8348 = 0x00000b43`,
both muxes on). `SENSORID_I2C_OFF_AT_EXIT=1` at build time adds the stock I2C-off (0x0202b648).

## Checks (all on build `95593b664363ac24`; `./run_emu_checks.sh` repeats them)

- **Emulator, sensors absent**, three start states (zeros; stock-like values; every pin register `0xffff`):
  every bus phase times out, the experiment ends at 1.36 emulated seconds, the image is still in its idle loop
  at 4 s. Exit table: `90a0` and `800c` bit 1 differ, "0 unexplained".
- **Emulator, invented device** at `dc` answering `3a` at `fc`: `id 3a MATCH` on both sensors, `78` and `42`
  NACK. This only exercises the acknowledge path; the controller model is a guess.
- **PB6 high at start**: "ABORT", no sensor-side write in the trace.
- **Keys**: UP reprints the report; POWER held 3 s gives the same power-off sequence as DOOM's.
- **[writes-report.txt](emu-out/writes-report.txt)** (all runs together, each write with its function):
  182 register/function lines, `problems: none`, forbidden pins changed: none. Everything not from
  `sensor_stock.c` is SDK code that the DOOM image also runs on the same registers.
- **[disasm-report.txt](emu-out/disasm-report.txt)** (every `l.mtspr` of the image, 275; DOOM has 326):
  `problems: none`. `sensor_stock.c`: all targets constant and in the list above. `main.c`, `stubs.c`: none.
  Banks A, B, E: only what DOOM has (PA7 by the UART; PE1, PE2, PE3, PE4 by the screen; three write-backs of
  unchanged bank B registers in `apx_buttons_shutdown` at power-off). No bank D write outside `sensor_stock.c`.
- `.venv/bin/python tools/ramlaunch.py sensorid/build/sensorid.manifest.json --dry-run` prints the plan and
  opens no USB device or socket.

## [re/sensor/notes.md](../re/sensor/notes.md) against the disassembly

No value in it was found wrong: both select sequences, 16 MHz, divider 143, 200 kHz, the four profiles. What
it leaves out or leaves ambiguous:

1. The I2C init ends with a STOP on the bus (0x020332f0).
2. 20 ms delay before each ID read (0x02049314).
3. The stock code ignores every acknowledge bit and its waits are unbounded.
4. MCLK set-up also toggles `8850` bit 26 and clears `8848` bit 5.
5. The page-select special case for id `c0` (not in this flash).
6. `8868` selector 0 is already on, code 16, from boot (0x02027a58); the probe runs with whatever code the
   last match left. The table column "8868 sel 0 code" is the config's byte 44.
7. The MCLK-off routine 0x0202f4ec has no caller: the stock firmware never stops MCLK.
8. "PD1 = power-down of sensor 0, `8868` bit 12 = power-down of sensor 1" stays an inference there and here.

## Not verified

- Anything on the real camera. The values of these registers when the image starts are unknown except `8348`.
- That the I2C controller behaves as the stock code implies (status bit 0 = done, bit 7 = no acknowledge),
  and that `9090` reads back (the restore writes what was read at entry).
- If `8868` bit 12 was clear at entry, sensor 1 is left as found, not in power-down.
- The debug link of the SDK accepts register writes from the host (`debug.c`, same as DOOM). The image does
  nothing with it by itself.
- The UART transmits on PA7 (the paper sensor's pin per the printer analysis), as the DOOM image does.
- The log ring is 4096 bytes and the report about 2.3 KB: read it soon after launch, or press a key to print
  it again.

## Running it (owner only)

    .venv/bin/python tools/ramlaunch.py sensorid/build/sensorid.manifest.json     # broker running, camera in stock mode
    .venv/bin/python tools/apxd.py logs                                           # the report; also on the screen
