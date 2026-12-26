# Lead notes: UART, timers and interrupts, RAM chip, screen, power bus, ELF, mistakes

Harness: reference-check/tests/build.sh (or1k-elf-as, .nodelay, origin 0x400) and run.sh
(runs vpcemu with the pieces). Macros in tests/lib/vpc.inc, ram.inc, pm.inc, panel.inc.

## 01 UART hello (tests/01-hello-uart.S) — PASS
- Pages: programs.md (build), uart.md (set-up), clocks-power.md (clock recipe, PLL1),
  boot.md (USB detach), cpu.md (SPR numbers).
- First run: failed once, due to my own build script (ld reads -Ttext as hex). Then passed.
- Gaps: uart.md's set-up does not say which clock gate the UART needs (none listed in
  clocks-power.md's gate table). The emulator did not need one. Not judged.
- Output on the camera is unobservable (no pad known; uart.md says so).

## 02 timer 1 interrupt at 100 Hz (tests/02-timer-irq.S) — PASS
- Pages: interrupts.md (steps, 0x4800/0x4804/0x480c), timers.md (regular interrupt, status
  register 0x98ac bit 5), cpu.md (status register 0x0018 bits 1, 2, 14).
- Ten ticks at 0.1 s, as the arithmetic gives.
- Mistakes (scratch copies, not in tests/):
  - No acknowledgement in the handler: the handler re-enters at once and the count reaches
    10 at 0 s. Matches interrupts.md ("a line stays pending until its block is acknowledged").
  - Bit 14 left clear (vectors "at the base in 0x50" not selected): the emulator still runs
    the stub at 0x50. interrupts.md says "Without bit 14 the first interrupt goes to the
    BootROM and the camera stops (seen)". DISCREPANCY: emulator does not follow the reference
    here (it reads SPR 0x18 = 0x400 at launch, bit 14 clear, and delivers to base 0x50).
- Gaps: interrupts.md's step list names "the base" as 0x0050 (a special register) and also
  the vector area; the wording "the base in 0x0050" vs "stub at base + 0x50" is easy to misread.
  The reference does not say what 0x480c shows for line 1 in the handler (it does: 4:0).

## 03 RAM chip start (tests/03-ram-start.S, lib/ram.inc) — PASS on the 4 MiB pattern; ANSWER CHECK FAILS in emulator
- Pages: ram.md (all steps, the table), clocks-power.md, boot.md (state).
- The steps run as written. A full 4 MiB pattern (address xor a5a5a5a5) reads back.
- ram.md step 5 says a 4 MiB chip gives 0d in bits 4:0 of 0xf844 and 1 in bits 4:3 of
  0xf848. The emulator reads 0 for both in a RAM-launched program (its manual: the answers
  are invented; for a launched program they are not modelled). So the reference's own
  check cannot pass here. Finding about the emulator.
- Gap: ram.md says "0x9800 = 700 ... set bit 0" (701) but clocks-power.md says 721 for the
  same register. timers.md gives "721 (or 700 then bit 0, as the ROM)". bit 5 unknown.
- Gap: the controller loop (step 2) is described in words; the rule "add 1 to the field of
  three bits below each one that is set" is clear enough, but the page does not say what
  the loop should do if a bit never clears (it waits and looks again, forever).
- Mistake (not in tests/): RAM start skipped, in a RAM-launched program: the emulator's
  RAM works anyway. The emulator's manual says a program launched into RAM finds the chip
  started. So this route cannot test the RAM start. Needs a flash or card start (helper A1
  covers flash starts).

## 04 screen (tests/04-screen-frame.S, lib/panel.inc, lib/pm.inc) — PASS
- Pages: camera/screen.md (reset, commands, orientation), soc/display.md (set-up, frame),
  camera/power.md (bus, turning on, backlight), gpio.md, clocks-power.md (gates).
- The picture (four grey bars, NV21 320 x 240 in RAM) shows correctly in the emulator's
  screenshot, after the bar-logic fix (a bug in my test, not the reference).
- Gaps found while writing it:
  - screen.md reset set-up step 1: "High: set bits 1:0 of 0x886c", but the formula right after
    it, (old & ~38000400) | 10000400, sets bit 10 and bit 28 and clears 27..29 and 10. The
    text and the formula disagree; bit 28 is not explained anywhere. I used the formula.
  - screen.md/display.md: no window for 36 = a0 (landscape as one reads). I used 2a = 0..319,
    2b = 0..239 (the picture's size, not the panel's native axes). It works in the emulator.
  - display.md: numbers without 0x (for example "0xc818 = 52081", "0xc920 = 10000") are hex;
    the text elsewhere uses decimal ("bits 14:13 = 2"). No rule says which is which.
  - display.md step 9: "Then 0xc800, 0xc818, planes, 0xc80c = 0, 0xa804 = 00800800" reads as
    a list of things to clear, but it is ambiguous whether the planes and 0xc818 go to 0.
    I cleared 0xc800, 0xc80c and wrote 0xa804 = 00800800; I left 0xc818 and the planes alone.
  - display.md gives the frame time as 11.8 ms, 12 ms and 12.1 ms in different places.
  - power.md step 10: "set 381f (not bit 10)": "set" could mean write the value or OR it.
  - power.md "Bus" section vs "Turning on" step 6: see the bus test below.
- Emulator: the backlight (PM 0x54 bit 6) and the panel's "lit" warnings worked as the
  reference says; the "old picture" warning fired when the backlight was on before any frame.

## 06 power bus, gate order (tests/06-bus-order.S) — the reference contradicts itself
- power.md "Bus": clear bit 17 of 0x8840 once, then commands.
- power.md "Turning on", steps 3 to 5 write registers 40, 42, 44 through the bus, and step 6
  opens the gate (bit 17). The note under the table says so explicitly.
- Read literally, the table fails. The emulator logs "the bus ... used with its clock stopped
  (8840 bit 17 set): it does nothing" and reads back 0 (a silent failure on the camera).
  With the gate open the write works (reads 6). So the program must open the gate first, as
  the "Bus" section says. The reference should say so in the "Turning on" table.

## ELF file (tests/mkelf.py) — NOT ACCEPTED by the emulator
- programs.md "A file for a program" was followed: ELF32 LE, OpenRISC 92, EXEC, PT_NOTE first
  at offset 0x94, PT_LOAD pieces at file offset = vaddr (mod 512), note VPCAM type 1 desc 48,
  CRC-32 zlib over the bytes before the CRC, then the pieces.
- vpcemu says "damaged: impossible headers" for every variant I tried (single piece or two,
  CRC order, CRC coverage, padding to 512, e_shentsize, p_flags, p_align, note vaddr). With
  namesz 5 it says "not made by vpc: no note", so the NUL in the name is needed (namesz 6).
- The emulator does not say which header is impossible, and I did not read its source to find
  out (not allowed). Conclusion: the page does not give enough to write an accepted file.
  Gap: missing e.g. the exact header checks, or the emulator is stricter than the page.
- Consequence: the emulator tests here load programs with --ram and --entry (same launch state,
  per emu/README.md).

## 07 instruction cache sync (tests/07-icache-sync.S, --cache-contents) — PASS
- cpu.md "After writing code": with --cache-contents the stale routine runs after an overwrite
  (returns 1, not 2) until the steps (data cache write back, I-cache off, empty 0x2008, on) are
  done (then 2). Without --cache-contents the emulator never shows the stale line, so the
  procedure looks correct regardless. Confirms the reference's claim within the emulator's model.

## Things that worked as written
- programs.md assembler recipe (.nodelay, reverse-bytes=4 for code and words, bytes as is).
- The gate, clock and watchdog numbers in clocks-power.md (for the blocks tested).
- interrupts.md entry/return steps (vector 0x50, handler saves what it changes, l.rfe).

## Assembler traps (not in the reference)
- GNU as 2.42 silently truncates l.ori/l.andi immediates above 16 bits (l.ori r3,r3,0x01000000
  becomes l.ori r3,r3,0). cpu.md mentions that such constants are built with movhi and ori, but
  does not warn that the assembler does not refuse the big one.
- l.andi zero-extends: an andi mask on a 32-bit register clears its upper half.
- ld reads -T addresses as hex (a decimal number gives a wrong address without an error).
- A macro that uses r4 as scratch clobbers a loop pointer kept in r4 (my bug, found by a fault).
- binutils-or1k-elf is not in apt until `apt-get update` is run (the package exists).
