# Reference check: is docs/hardware enough to write programs?

How to read this. **[seen]** = I ran it myself in this session and read the output (the lead's runs, in
`tests/01`–`07` and scratch variants of them). **[helper]** = a claim from a helper agent's report,
re-run by me only where marked. The helpers' programs are in `tests/` and their notes in `notes/`.
The power/USB/printer helper (programs 50–59) was stopped before it finished; its results are not
counted here, and its notes are incomplete.

## Verdict

**Enough to start, with gaps.** A reader who uses only the reference can, with the emulator, get a
program running that prints over the UART, takes a timer interrupt, starts the RAM chip and checks
4 MiB, draws a picture through the compositor on the screen, switches the power chip's bus and
backlight, drives the copy channels, rotation engine and packer, reads the keys, reads the flash ID,
and boots from a flash or card image with a header.

Not enough for these, without guessing: a file the emulator accepts as a program (the ELF convention
in `programs.md` is not enough, see gap 2); writing an SD card (no working order found); decoding a
JPEG (output layout missing); the sound sample format for the microphone; the flash CRC-16 header
field; sensor and I2C details (partly). Several pages contradict each other (gaps 1, 4–7).

## Gaps in the reference, most useful first

1. **Power bus gate order** — `camera/power.md`, "Bus" vs "Turning on". The "Bus" section clears bit 17
   of `0x8840` once, before any command. The "Turning on" table writes registers 40, 42 and 44
   through the bus in steps 3–5 and opens the gate only in step 6. **[seen]** Read literally, the
   table's writes do nothing: the emulator logs "the bus to the power chip is used with its clock
   stopped ... it does nothing" and reads back 0. With the gate open, 40 reads 6. The table should say
   to open the gate first.

2. **Program file (ELF) convention** — `soc/programs.md`, "A file for a program". I built a file from
   the page: ELF32 LE, machine 92, PT_NOTE first at 0x94, PT_LOAD pieces at file offset = address
   mod 512, note `VPCAM` type 1 with 48 bytes of description, zlib CRC-32 over the bytes before it
   and then the pieces. **[seen]** `vpcemu` says "damaged: impossible headers" for every variant I
   tried (single or two pieces, CRC order and coverage, padding to 512, `e_shentsize`, segment flags,
   alignment, note address). With the name stored as 5 bytes it says "not made by vpc: no note", so the
   name needs its NUL. I did not read the emulator source to find the failing check (not allowed). The
   page leaves the header checks unstated, so a reader cannot write an accepted file from it alone.
   `tests/mkelf.py` is the attempt.

3. **RAM chip answers and clock value** — `soc/ram.md` step 5 says a 4 MiB chip answers `0d` in bits
   4:0 of `0xf844` and `1` in bits 4:3 of `0xf848`. **[seen]** The emulator reads 0 for both in a
   RAM-launched program, so the page's own check fails there (the emulator's manual calls the answers
   invented). Also `ram.md` writes `0x9800 = 700` then bit 0 (701), `clocks-power.md` says `721`, and
   `timers.md` says either "721, or 700 then bit 0"; bit 5 of the control is unknown. **[seen]** the
   RAM start itself works as written: a full 4 MiB pattern reads back.

4. **Interrupt vector base with bit 14 clear** — `soc/interrupts.md`: "Without bit 14 the first
   interrupt goes to the BootROM and the camera stops (seen)." **[seen]** In the emulator, with bit 14
   clear (`0x18` reads `0x400` at launch) and vector base 0, the stub at `0x50` still runs and counts
   ticks. The emulator does not follow the page here. `cpu.md` is also unclear about whether bit 14
   selects the exception base ("[helper]": the emulator ignores it for exceptions too).

5. **Screen reset line** — `camera/screen.md`, set-up step 1. The text says "High: set bits 1:0 of
   `0x886c`", but the formula right after it, `(old & ~38000400) | 10000400`, sets bit 10 and bit 28
   and clears bits 25, 27–29 and 10. Bit 28 is not explained anywhere. I used the formula; the screen
   came up. **[seen]**

6. **Landscape window and notation on the screen pages** — `camera/screen.md` and `soc/display.md`
   give no window (`2a`/`2b`) for command `36 = a0`; the panel's 240/320 axes are described only for
   `00`. I used columns 0–319 and rows 0–239, and the emulator drew the picture correctly. **[seen]**
   `display.md` writes hex without `0x` (`0xc818 = 52081`, `0xc920 = 10000`), while other places use
   decimal ("bits 14:13 = 2"); no rule says which. Step 9's "then `0xc800`, `0xc818`, planes, `0xc80c`
   = 0" reads as a clear-list, but it is ambiguous. Frame time is given as 11.8, 12 and 12.1 ms in
   different places. **[seen]** the frame pieces themselves work as written.

7. **Clock gates and reset state** — `clocks-power.md` gives the gate bits but not the reset state.
   **[seen]** a closed gate stalls the block silently in the program: with the screen and compositor
   gates closed, no frame is sent, no pixels reach the panel, and the frame-done loop waits forever.
   The emulator logs one line. The UART, the SD block and the ADC appear in the table only partly; the
   UART has no gate bit listed at all. **[helper]** keys ADC with gate closed reads 0 silently.

8. **Assembler traps not warned about** — `cpu.md` says constants are built with `movhi`/`ori`, but not
   that GNU as 2.42 silently truncates a 32-bit immediate in `l.ori`/`l.andi` (`l.ori r3,r3,0x01000000`
   becomes 0), that `l.andi` zero-extends (so masking a 32-bit register with `andi` clears its top
   half), or that `ld -Ttext` reads hex. **[seen]** all three, in my own early programs. `programs.md`
   also does not say that `binutils-or1k-elf` needs an `apt-get update` first. **[seen]**

9. **Cache procedure** — `cpu.md` "After writing code": the steps work as written. **[seen]** With
   `--cache-contents`, an overwritten routine runs stale (returns the old value) until the steps are
   done. The page is right; the emulator shows the effect only with that option.

10. **Helper-found gaps (claims, not re-run by me unless noted):**
    - `soc/sd.md` "Writing": "then the DMA" gives no address, length or start bit. The helper's
      writes did not complete for 17 orders it tried. **[helper]**
    - SD pins: no statement of which of PA0/PA1/PA2 is clock, command or data, nor PA0's direction; the
      set-up omits a bit `gpio.md` says is needed; bit 4 of `0x9880` (the ROM uses it) is not in
      `sd.md`. **[helper]**
    - `clocks-power.md` watchdog: reads of `0x880c` are "1d whatever had been written" and also "bit 4 it
      runs"; no value after a stop; times 0–3 have no value. **[helper]** Expiry at 0.46 s matched
      (watchdog selector 4). **[helper]** under `--restart` expiry stops the emulator but writing `0x39`
      restarts it.
    - Exceptions: which special-register reads fault (0–2 are listed as reading `65803200` with no fault
      statement; the emulator README says 1 and 3 fault). The bus-error saved address "was not written
      down". **[helper]** `l.adrp` at vector 0x70 with the address in `0x40` and +4 to skip works. **[helper]**
    - Flash boot header: `0x03c`–`0x03f` send status command `0f` and `13` for a NOR chip without saying
      what a NOR chip does with them (`flash.md` gives status as `05`). CRC-16 (flag bit 7 of `0x039`):
      no polynomial, seed, byte order or `0x9260` read value, so a CRC-flagged header cannot be built from
      the page. **[helper]** A program that returns with r11 other than 6 makes the ROM retry the same
      source forever (199 MB read observed). **[helper]**
    - `soc/spi-flash.md`: when the done bit clears after a start is not stated; `0x9248 = 0` in set-up
      step 4 is unexplained. **[helper]**
    - `adc.md`: "wait some microseconds after a change of channel" gives no time; nothing says what
      supplies the key ladder. **[helper]**
    - I2C: command semantics ("set bit 4", "set bit 0": exact value or OR?), no done-wait after start, PD15
      listed as input though the controller must drive it. **[helper]**
    - `sensors.md`: "the table leaves page 1 chosen" is wrong (it ends with `fd 00`); "writing any of
      08–29 stops the pictures" does not match the table, which sets 17 of them and not 08. **[helper]**
      The emulator agrees with the 17. Selector 0 level is `0e` in `sensors.md` and `10` in `power.md`
      and `clocks-power.md`. **[helper]**
    - `capture.md`: `286` is hex but unmarked; "(640 << 16) / (w / 2)" does not define `w` and gives 4.0
      for a 2:1 scale; "set `8008005a` in `0xb014`" could mean write or OR. **[helper]**
    - JPEG decode: the output layout is not given (raster with the `0xc0c0` stride, or 8×8 blocks?), and
      the quantiser order is only "the file's". **[helper]** JPEG encode: `0xc0a4` (8, then `0x320`) has no
      stated meaning, `0xc030 = 03000258` is unexplained, `0xc014`'s "bits 29:28 set" is unknown, and the
      error mask "any of 89 with bit 6 clear" is unclear. **[helper]**
    - Audio/microphone: no sample format anywhere (signed or offset, which half-word first, which bits).
      **[helper]** `audio.md` says `0x886c` `3c1f` sets bit 10 (the screen reset); `power.md` step 10 says
      `381f`, "not bit 10". **[helper]**
    - `copy.md`: channel spacing "0x8900 + 10 n" is wrong; the channels are 0x10 apart. **[helper]** The
      packer's byte order and whether bit 0 or bit 1 of `0xd014` means done are not stated. **[helper]**
    - `memory-map.md` gives the overlay palettes as `0x000507de…, probably`; `display.md` gives `0x50000`
      (which the emulator uses). **[helper]**
    - `soc/i2c.md`, `soc/sd.md`, `soc/usb.md`, `soc/jpeg.md`: links to `re/` (outside `docs/hardware/`)
      appear in `display.md` and `copy.md` sources. **[helper]**

## Emulator limits

- **[seen]** A RAM-launched program (`--ram`/`--entry`, or an ELF) finds the RAM chip started, so a
  skipped RAM start is invisible in that mode. Only a flash or card start can test it.
- **[seen]** The chip answers `0xf844`/`0xf848` read 0 (gap 3).
- **[seen]** The ELF loader refuses a file that follows the page as far as I can tell (gap 2).
- **[seen]** Interrupt vector selection ignores bit 14 (gap 4).
- **[seen]** Stopped clocks and gates stall a program silently (gap 7); the emulator logs one line.
- **[seen]** The UART output is line buffered: text without a newline does not appear, so a last line can
  be lost silently (the helper hit the same).
- **[seen]** Many unmodelled special-register writes and reads log a line each; these are noise, not failures.
- **[helper]** The SD write never completes for any order tried (possibly a page gap, possibly the model).
- **[helper]** The SD clock gate and pins are not modelled in a RAM launch; closed gate and missing pins
  pass silently.
- **[helper]** The CRC-16 register (`0x9260`) is storage only; a CRC-flagged flash header boots only with a
  low word of `0xffff`.
- **[helper]** The JPEG decoder gives wrong output for a valid file that PIL decodes correctly (the
  `0xc0c0` stride and the 4:4:4 sampling words are ignored). Not settled whether the page or the emulator
  is at fault.
- **[helper]** Tearing period: 19.04 ms by default; `--te-ms 20` gives 20 ms; `--te-ms 25` or `30` stops
  after two events.
- **[helper]** `--dump ADDR:LEN:FILE` reads LEN as hex, while the environment variable reads decimal.
- **[helper]** Cache: a RAM write made behind the CPU's back is seen at once; dirty lines are not kept.
- **[helper]** The copy channels read CPU-written RAM without a clean, unlike the rotation engine, packer
  and compositor.
- **[helper]** The microphone analog-stage bit and PE3's pin setting have no effect on the output.
- **[helper]** Running `vpcemu` with no arguments starts the stock firmware from `dumps/` rather than
  printing the options (`--help` prints them; I used `--help`). **[seen]** that `--help` prints the list.
- **[helper]** `delay_ms` in our harness cannot wait much over 0.5 s (the 14-bit timer wraps). This is a
  harness limit, not the emulator's.

## What worked as written

- Assembler recipe in `programs.md`: `.nodelay`, `or1k-elf-as`, linked at an address, code and words
  byte-reversed, bytes as they are. **[seen]**
- UART set-up and send in `uart.md`. **[seen]** (`hello from the reference` at 144 MHz.)
- Periodic timer interrupt and the vector steps in `interrupts.md` and `timers.md`. **[seen]** Ten ticks
  at 100 Hz (`irq: 10 ticks`, at 0.1 s).
- RAM chip start in `ram.md`, steps 1–7 and the controller table, with the answers caveat. **[seen]** 4 MiB pattern.
- Screen: power-on order in `power.md` (with the gate open first), reset, panel set-up, the frame recipe in
  `display.md` (steps 3–9) and the backlight. **[seen]** Four grey bars shown, backlight on.
- Cache sync steps in `cpu.md`. **[seen]**
- **[helper]** Keys: all seven keys read as the table in `keys.md` says; idle `0x3ff`.
- **[helper]** Flash: identity `5e4015`; 512 bytes from address 0 match the image.
- **[helper]** Flash and card boot: a header with a valid sum in the flash runs; a header in sector 0 of a
  card runs; one in sector 1 is refused; a valid flash wins over a valid card.
- **[helper]** Watchdog fed keeps running; not fed expires near 0.46 s.
- **[helper]** Exceptions: illegal instruction and bus error handlers work as the page says.
- **[helper]** Overlay, rotation engine, packer, copy channels (0 of 256 wrong), 400 Hz loudspeaker square wave.
- **[helper]** Image sensor ID `39` and the table's 349 pairs acknowledged; capture gives three 320×240 NV21
  frames that match the scene.
- **[helper]** JPEG encode produces a 864-byte JFIF file that PIL decodes to the source picture.

## What I did not try

- Flash writes (not allowed here) and any real camera (none here).
- SD writes that work (none found), SD four-line mode (the page says never), multi-block, CMD6.
- Watchdog selectors 0–3 and 5–7 (only 4 timed).
- The USB device, the printer and the alarm/clock (the power/USB/printer helper was stopped; its results
  are unreviewed and not counted here; see its notes file).
- Overlay 1, gamma tables, 8 kHz and 32 kHz sound, a second microphone block, tearing with a frame in panel order.
- Timing of copies and the packer; DMA and key-bit modes of the flash; three-key combinations; a start with
  POWER held.

## Files

- `reference-check/tests/`: programs and their build and run harness. `build.sh NAME ORIGIN`,
  `run.sh NAME ORIGIN [vpcemu options]`, shared macros in `tests/lib/`. Start with `01`–`07`.
- `reference-check/tests/mkelf.py`: the attempted program-file writer (gap 2).
- `reference-check/notes/`: one notes file per group (lead, keys-flash, sd-watchdog-exceptions,
  picture-sound, sensors-jpeg, power-usb-printer). The helpers' notes contain their per-device detail.
