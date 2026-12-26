# Reference check: can we program the camera from `docs/hardware/` alone?

Scope: `docs/hardware/` and `emu/README.md` only. The emulator was built and run (`vpcemu --entry 2000000 --ram 2000000:FILE`).
No other file was read, no source, no web. Programs are in `tests/`; each one's output is in its section below.

**Caveat that governs everything below.** Every result here is from the emulator, not from a camera. The emulator's model is
built from the same knowledge as the reference, so an agreement between them shows that the reference is self-consistent
and that its steps work in the model. It does **not** show that the real chip behaves so. Nothing was run on hardware.

## Short answer

For the three devices tried, the reference gave enough to write working bare-metal code without any other source: the UART
(text out), the pin level register (PA7), the watchdog, the free-running counter, and the ADC key ladder. The steps in the
reference worked the first time in the emulator, with two exceptions that were my own errors and one gap about instruction
encodings (below). The reference is not enough to build a program in this container, because it names an assembler
(`or1k-elf` binutils) that is not installed and does not say how to get one. I encoded the instructions by hand.

## How the programs were built

- No OpenRISC assembler is present here (`or1k-*` not found). `tests/orasm.py` encodes the handful of instructions needed,
  from the standard OpenRISC opcode map (not from the reference, which has no encoding table). Output is little endian,
  one word at a time, as the reference says the CPU reads it.
- `tests/uart_hello.py` -> `tests/uart_hello.bin` (272 bytes, entry 0x02000000).
- `tests/gpio_counter.py` -> `tests/gpio_counter.bin`.
- `tests/adc_keys.py` -> `tests/adc_keys.bin`.

## Results, per device

### 1. UART on PA7 (uart.md, "To set it up" then "To send a byte") — **observed in emulator output**

Steps taken exactly as written: `0x8340` = `c0`; set bit 7 of `0x8100`; clear bit 7 of `0x8040`; `0x9084` = 1249;
`0x908c` = `30`; `0x9080` = `10`; then per byte: write `0x9088`, poll bit 1 of `0x908c`, write `1` to `0x908c`.

Output seen: `[uart] HELLO`. This matches the reference's sequence and its figure of 1249 for 115200 at 144 MHz (144e6/115200 - 1 = 1249).

- Gap (seen): the reference's notes for `0x908c` read "bit 0 a byte has come, bit 1 a byte has gone" (uart.md) and "0 a byte has come, 1 a byte is sent" (registers.md). Same meaning, different words. Minor.
- Gap (seen, my error): when I cleared bit 7 of `0x8100` for a GPIO test, then used the UART, the emulator warned that "the UART sends with its output on no pin (8100 bit 7 = 0; PA7 wants 6 and 1)". That is consistent with uart.md, which says bit 7 of `0x8100` must be set for the UART. The reference does not say that the GPIO and UART set-ups conflict on that bit, which a reader would need to know.

### 2. Watchdog `0x880c` (clocks-power.md, registers.md) — **observed in emulator output**

- Without a feed, the emulator reset the program at 1.82 s ("selector 5 (1.82 s)"), with no feed in the program. The reference says a feed is `0005000n` and gives the periods (time 4..7 = 0.46, 1.82, 7.31, 29.1 s), but it does **not say which time is in force when a program starts**. The emulator starts it at 5. That is a gap, and the value is **inferred from the emulator** only.
- With `0x00050007` written in the loop, the program ran 4 s with no reset. Observed.
- Not tested: `5500` (stop) and the "bit 4 reads 1 when it runs" claim.

### 3. PA7 level register `0x8000` and direction `0x8040` — **observed in emulator output**

PA7 set as a program pin (`0x8040` bit 7 clear, `0x8100` bit 7 clear), level set by read-modify-write of `0x8000`, then
read back: the read-back bit 7 was 1, output `H`. Observed.

Not tested: driving it low, pulls, the "in use" register `0x8380`, and the note that a read touches neighbouring pins.

### 4. Free-running counter `0x9804` (timers.md) — **observed moving; rate NOT checked**

Read at the start and after a delay loop (about 1.8 s emulated); the two readings differed, so output `C`. This shows the
counter runs, not that it runs at 32768 Hz. The reference says it turns over every half second. I did not check that.
The delay loop was itself not timed against the counter, so the rate is **untested**.

### 5. ADC, key ladder (adc.md "One reading", keys.md) — **observed in emulator output**

Followed the steps: clear bit 29 of `0x8840` (clock gate); `0x9170` = `10` + channel 3; `0x9174` = 71; wait ~14 us (estimated as
about 2000 cycles at 144 MHz, not timed); set bit 7 with channel 3; wait for bit 6 to clear; read `0x9178`.

Output `N`, meaning the reading was 1023, which the reference says is "no key". Observed. The reference's claim that the
ADC reads 1023 with no key is consistent with the emulator's model. Not tested: any key pressed, the 14 us wait being
the shortest, or the channel-change rule.

## Gaps and things that mislead (from reading, and from the runs)

1. **No instruction encoding table, and no assembler path that works in a plain container.** `soc/programs.md` says the
   build is "with GNU binutils as distributions have them" (`or1k-elf`), and it does not say where to get it. I had to
   hand-encode from outside knowledge. **Inferred** that this blocks a reader who has only the reference. Seen: no or1k tool here.
2. **The watchdog's period at program start is not stated** (see 2 above). A first program that does not feed the watchdog
   resets within 2 s, which a reader would not expect. Seen in the emulator; inferred for the camera.
3. **The `l.nop` word.** I first encoded `l.nop` wrongly (`0x54000000`, top opcode 0x15) and the emulator flagged it as an
   unknown instruction. The reference's `0x15000000` for `l.nop` (in emu/README.md, the BootROM table, not in docs/hardware) is
   the right word. docs/hardware has no encoding table at all, so this check could not be made from docs/hardware alone.
   Seen (my error, caught by the emulator).
4. **PA7 is three things at once** (UART, LED, paper sensor), and the reference says so (board.md, uart.md). A program needs to
   know which one it is using before it writes `0x8100`. The reference is clear here; I only note that the two set-ups
   conflict on bit 7 of `0x8100`, which a reader could miss.
5. **Wording of UART status** differs between uart.md and registers.md (see 1). Minor.

## What was not tried (time, and rules)

- Nothing on hardware. Nothing in flash, card or USB.
- Not tried: SPI flash, SD card, USB, I2C and the sensors, the screen, the printer (PA9/PB6 are the print head's strobe and
  supply, so I did not drive them even in the emulator), the JPEG and the compositor, the sound, the PMIC, the power-off.
- Not checked against the reference's numbers beyond the UART divider (1249 = 144e6/115200 - 1).

## Files

- `REPORT.md` (this file)
- `tests/orasm.py`, `tests/uart_hello.py`, `tests/gpio_counter.py`, `tests/adc_keys.py`, and the `.bin` files they write.

Run: `vpcemu --entry 2000000 --ram 2000000:tests/uart_hello.bin --seconds 4` (and the same for the other two; expected `HELLO`,
`HC`, and `N`).
