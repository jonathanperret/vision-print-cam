# Is `docs/hardware/` enough to write bare-metal programs?

## Verdict

**Yes.** From the reference alone, with stock `or1k-elf` binutils, I got a UART hello, a picture on the screen and a flash image of my own
that boots through the BootROM and starts the RAM chip. Nearly every device could be driven as written.

Gaps that stopped me or made me guess:

- **SD card writing does not work from the page.**
- **JPEG encoding needs a guess** about the code table.

Everything else is minor. All of this was run in the emulator only, so it says nothing about whether the values are right on the camera.

## Gaps in the reference, most useful first

| # | Page | What is missing or misleading |
|---|---|---|
| 1 | `soc/sd.md`, "Reading sectors" | **Writing is one sentence**: "command first, then the DMA, then wait for bit 15". It does not say which writes start a sending DMA, when bit 1 of `0x9880` is set, or whether `0x9884` is written. Reading has four exact steps; writing needs the same. Command 24 is answered, then bit 15 never comes. Seven orders of `0x9890`, `0x9894`, bit 1 and `0x9884` all timed out. The fault may be in the emulator's card model: I cannot tell without reading it. |
| 2 | `soc/jpeg.md`, "Encode" | The code table is `(length − 1) << 12 \| code`, 16 bits. The usual AC codes are up to 16 bits long and do not fit in 12. I stored the **low 12 bits**; the emulator then made a file that Pillow opens. The page should say what goes there. |
| 3 | `soc/boot.md`, "Code before the load" | The listing reads with `.word 1  # from sector 1`. The read routine counts from the start of the card, while the header's field `0x024` counts from the header's sector. With a header in a partition the listing would read the wrong sectors. Not tried with a partition. |
| 4 | `soc/i2c.md` | It does not say that no "done" follows the start command `80`. The write recipe has no wait there, but "give every wait an end" and the status bit 0 led me to wait after it, and it timed out on every transaction. One line would do. In the read recipe, "start, address + 1" also leaves the send steps to be inferred. |
| 5 | `soc/sd.md`, "Set-up" | The argument of ACMD41 is not on the page (`soc/bootrom.md` has `40ff8000`). I used `40300000`, from the SD specification. |
| 6 | `soc/cpu.md`, "Caches" | No single recipe for turning the data cache on, although `overview.md` step 2 asks for it. I wrote `02000000` to `0x1808`, then set bit 0 of `0x1800`. It does not say whether a range operation (`0x180c`, `0x1814`) is done when the next instruction runs. I assumed so. |
| 7 | `soc/display.md`, "From picture to panel" | Step 5 does not give the layout of `0xc928` / `0xc92c`. It can be inferred from the landscape table below it. |
| 8 | `soc/uart.md` | The set-up omits the "in use" bit (`0x8380`), which `soc/gpio.md` asks for on every pin. It worked without; the emulator does not judge it. |

Where the page was right and I was wrong: the picture address and printer phase bugs I had were my own (registers overwritten by my routines).

## The emulator's limits

**A program launched into RAM finds much already set up** (pins, routes, supplies, RAM chip, panel). Leaving out a set-up step often passes. Only
clearing it shows anything. A flash image boot is the stricter test for supplies, RAM chip and panel.

Refused or lost where the reference says otherwise, or passed where it should not:

| Seen | Detail |
|---|---|
| **Timers 1–3 do not count when polled** | Unless the program lets interrupts in (timer 3 also with `--timer3`). `soc/timers.md` uses them as stop watches: such a program reads 0. |
| Missing register | `0x8ffc` reads 0, no vector `0x20`. Only registers 0–3 fault. The reference says any missing one does. |
| Interrupts without bit 14 of `0x0018` | Nothing happens. The page says the camera stops. |
| DMA addresses | A compositor picture at `0x2c`, or a colour plane 4 bytes off the 32-byte rule, is accepted silently. |
| No supplies after a flash boot | Runs on. A camera would turn off when POWER is let go. |
| RAM calibration (`0xf818`) left out | Passes. |
| JPEG block never released from reset | Passes. |
| I2C pins cleared in `0x810c` | The sensor still answers. |
| Sensor asked 1 ms after start (RAM launch) | Answers: the supply was already on. |
| Factory word at `0x4fa8` | 0, so a program following `camera/power.md` takes the fallback 800. |
| Log noise | Working timer and interrupt registers are logged as "unmodelled: stored only". |

**Caught well**, each with a clear message: closed clock gates (screen, flash, SD, ADC, sound, timers, USB, rotation); SD and flash pins or
selector missing; UART on no pin (with `--uart-pin`); jump to an unstarted RAM chip; sensor clock or data pins missing; data cache not written
back, and old instruction cache (with `--cache-contents`); overlay outside the picture; unaligned CPU access; print head strobe rules; PE15;
flash writes.

## What worked as written

"First run" means the first run of a correct transcription; my own coding slips are noted.

| Device | Pages | Result |
|---|---|---|
| Build recipe, ELF container | `programs.md` | First run, both `--ram` and the ELF file |
| Start-up, clock at 144 MHz, UART | `overview`, `clocks-power`, `uart` | First run |
| Screen | `display`, `screen`, `power`, `gpio` | Second run (my register slip) |
| Overlay, order 3, landscape-in-panel-order | `display` | First run |
| Tearing event, 19.04 ms | `display` | Intervals of 624 ticks. The first wait can return at once or early |
| Timers, both interrupt vectors, free counter | `interrupts`, `timers` | First run; 100 and 50 per second, 6 cycles per loop turn |
| Exceptions, skipped instructions, CPU stop | `cpu`, `memory-map` | As written, with register 1 as the missing one |
| Instruction cache | `cpu` | Old code runs until emptied, as written |
| Watchdog | `clocks-power` | Expires 0.46 s after the last feed. Reads `1c`; the page saw `1d` |
| Keys | `adc`, `keys` | All seven, and PRINT + DOWN reading as M |
| Power chip, clock, alarm, memory, battery, lamp, power off | `power` | First run but for my ADC routine |
| SPI flash: identity, read by byte and DMA, erase, program | `spi-flash`, `flash` | First run (writes in the emulator only) |
| SD: set-up, identification, one-sector read | `sd` | First run. Writing: gap 1 |
| Copy channel, rotation engine, packer | `copy` | First run |
| Sound out and in | `audio` | First run; play and record take the expected time |
| Sensors and capture | `sensors`, `i2c`, `capture` | Picture after gap 4; the 349-pair table copied from the page |
| JPEG decode | `jpeg` | First run (file parsed and tables laid out on the computer) |
| JPEG encode | `jpeg` | With gap 2 |
| USB, endpoint 0 | `usb` | Enumerated, address and configuration set, first run |
| Printer, black and white | `printer` | Paper image right way round, after my own phase bug |
| Flash image and card image with header, RAM chip start | `boot`, `ram`, `power` | First run, through the real BootROM |

## Assumptions

- ACMD41 argument `40300000`; bit 1 of `0x9880` set for sending (gap 1).
- 12 bits of the Huffman code in the encoder's table (gap 2).
- Data cache on and range operations as in gap 6.
- Flash header: flags `05`, and the "Here" values for `0x038`–`0x048`.
- General knowledge used: SD commands, USB descriptors, baseline JPEG and its standard tables, BT.601.

## Not tried

Pin interrupts; timer pulse outputs; second SPI; parallel output; block `0x8980`; UART receive; second I2C; second JPEG block; 4:2:2 decode;
the scaler, gamma, matrix and background; SD multi-block, high speed and four lines; a header in a card partition; scrambled programs and the
flash key; USB data endpoints; the USB loader's `cb` command; ROM routines other than service 24; grey printing.

No camera: nothing here touched one.
