# Reference check: can the camera's harder devices be programmed from `docs/hardware/` and `emu/README.md`?

Scope: only `docs/hardware/` and `emu/README.md` were read (plus the page each of those links to, as needed). No source, no other notes,
no web. The emulator was built (`cargo build --release -p vpcemu`) and run. Programs are in `tests/`.

Key of the evidence column: **seen** = in a program's output or the emulator's log/screenshot, here; **inferred** = from reading the
reference, not tried; **not tried** = not done in the time.

## Toolchain (blocks the list before item 1)

- **seen**: no OpenRISC assembler is installed: `or1k-elf-as` and the like are absent; `clang` has no `or1k` target; `llc` has no `or1k`
  backend. `docs/hardware/soc/programs.md` says to use "a stock assembler" (binutils `or1k-elf`, 2.42) and gives the commands, but says
  nothing about where to get it. Without it, no program can be built from the reference alone.
- Workaround used: a 60-line Python encoder, `tests/asm.py`, for the OpenRISC words used (movhi, ori, addi, sw, sb, lwz, sf*, bf, bnf, j,
  mtspr, mfspr, add, and, or). Encodings are the standard OpenRISC 1.0 ones, written from memory, not from the reference (which lists none).
  This is **inferred** to be right; the emulator ran the code, which is evidence it decodes as intended.

## Item 1: a picture drawn by us. NOT achieved

What was done:
- `tests/draw5.py` (the final version): draws a 320x240 horizontal luma ramp and neutral chroma in NV21 planes in PSRAM, sends the panel
  its commands (out of sleep, MADCTL 00, 16-bit pixels, window, write memory, display on), then the compositor setup from
  `display.md` ("A landscape picture in the panel's order" table), starts the frame, waits for the events, and feeds the watchdog.
  Output: `tests/draw5A.png` (black). Earlier variants: `tests/draw1.png` (black).

Findings from the run (**seen**):
- The frame completes: the program's wait on `0xa804` bit 3 and `0xc80c` bit 0 returns, and the emulator reports `1 DMA frames`.
- The emulator reports `0 panel pixels` and logs `panel: hardware reset` **1943 times** during the frame (only when the frame is started;
  the same panel commands without the frame give no such lines; the compositor configuration without starting it gives none).
  Because the panel is reset each time, the picture stays black. Bisected (`tests/bis1.py` .. `bis4.py`, **seen**): `0xa800` = `11`
  alone, and then `0xc800` = 3, give no lines; the **send start** `0xa800` = `13` gives the 1943 lines and 1 DMA frame; `0xa85c` = 0 in
  place of `02100008` makes no difference. So the send itself resets the panel. Not found why. (The 1943 is the same in every run.)
- Panel commands as single bytes (`0xa858`, PE2 low for a command, high for data) work: the log has `switched on (29)` and 17 PIO bytes.
- The screen page's reset-line sequence (`0x886c`/`0x8874`, 50/100/50 ms) was run as written: no change in the 1943 lines.
- `0xc818` values: `52081` (`0xCB71`) has bits 10:8 = 3, and `52481` (`0xCD01`) has bits 10:8 = 5. The page calls 52081 "the usual",
  "order 0" in one place and the landscape table calls 52481 "order 4". **These do not agree with the page's own bit table** (order =
  bits 10:8). The emulator's log agrees with the arithmetic ("order 5"). Whichever value the page means, one of the two is wrong.
  **seen** (log) for 52481 = order 5.

Hypotheses not settled (**inferred**, untested): the frame's pixels reach the panel as commands (PE2 level during the send; PE2 was set high
after `2c` in the final version, with no change);
the picture's geometry (landscape 320x240 in memory sent to a 240x320 window) is wrong for the panel; a missing step between
the controller's start (`0xa800` = `11`, `13`) and the first pixel.

## Item 2 (timer interrupt changing the screen): not attempted

The screen does not yet show a picture (item 1), so there is nothing to change on it. Not started.

Depends on item 1 (no picture to change). The timer and interrupt pages were not read in this session.

## Item 3 (write a file's worth of data to the card and read it back): WORKS IN THE EMULATOR (with a caveat)

- `tests/sd_test.py` (program) and the run: `vpcemu --ram 2000000:tests/sd.bin --entry 2000000 --sd card.img --sd-out card.out`, with
  `card.img` a 16 MiB zero file (`dd`). Steps from `soc/sd.md`: controller set-up (`0x9880`, `0x9888`), CMD0, CMD8, ACMD41 loop until bit 31,
  CMD2, CMD3 (RCA), CMD7, CMD16 (512), then 64 sectors: CMD24, data by DMA (bits 4 and 5 of `0x9884`), wait bit 15, CMD13 until the card is
  ready; then 64 reads with CMD17 and DMA receive.
- **seen**: the emulator logs `SD card: 200 commands, 64 blocks read, 64 blocks written`. The read-back (`tests/rbuf.bin`, 32 768 bytes)
  is byte-identical to what was written (`tests/wbuf.bin`), and `card.out` holds the same bytes at sectors 0x1000 to 0x103f.
- **caveat**: `emu/README.md` says the card and its controller are **invented** (written from `sd.md`, not measured). So this shows our
  reading of `sd.md` works against our model of the card; it does not show that the real card or controller behaves so.
- Reference notes found while doing it (**seen**):
  - The `sd.md` set-up says "`0x9880` = 0, then `42`", but the write and read steps need bit 1 of `0x9880` set for a write and clear
    for a read; the page says so only in the write steps. Followed as written.
  - `sd.md` gives the reply kind per command; CMD0 with reply kind 2 is needed (kind 1 was not tried). Command-done bit 17 of `0x9880`
    then came.
  - In the command's argument step, the page says write "argument" to `0x989c`, and "command number + 40" to `0x9898`; the order
    matters only in that the write to `0x989c` must not be overwritten by a helper that uses the same register (a bug in my code, not
    the page).

## Item 4 (program started from a flash image through the BootROM): not attempted

Requires the boot header (`soc/boot.md`), the PSRAM start from the bootstrap (`soc/ram.md`) and the flash image; the emulator's
bare-chip start states "no PSRAM, no supplies, reset values **invented**". Not tried in 15 minutes.

## Item 5: not attempted.

## Other places where the reference is incomplete or misleading

0. The `0x8010` / PE2 path: the screen page says PE2 is driven by bit 2 of `0x8010` (**seen** as working for commands: the panel responds).

1. `programs.md`: needs a binutils `or1k-elf` that the reference does not say how to get; no encoding table for the instructions.
2. `display.md`: the `0xc818` values above do not match the page's own bit table (see item 1).
3. `display.md` "Sending a frame" step 2 and "A landscape picture" table: the panel's window, memory write and data line are described,
   but the sequence that gets pixels past the panel's command state is not stated precisely enough to reproduce here (see item 1).
4. `emu/README.md` says the panel "is initialised and lit up" for a RAM launch; a RAM launch here still showed the frame reset problem.
5. The watchdog feed `0005000n` (`registers.md`) does work: with `n = 7` a program kept running past the 1.82 s expiry.
