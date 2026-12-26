# keys-flash: notes of the reference check (programs 10 to 17)

Written from docs/hardware/ only (plus emu/README.md for the emulator's own claims, and the harness). No camera. No flash was written; the only flash commands sent are 9f (identity) and 03 (read). Scratch images and the image builder are in /tmp/claude-0/s/542776341909/scratchpad/kf/ (mkimg.py, flash-good.bin, card-good.img and the variants there).

Files here: tests/10 to 17 .S programs, tests/lib/kf-adc.inc and tests/lib/kf-flash.inc (helpers, knobs for the mistake tests as .set lines), tests/13-keys-settle-control.S (control for 13).

Conventions used: run.sh NAME 0x400; the ADC readings are printed as 8 hex digits.

## 1. Keys (ADC channel 3): programs 10, 11, 12, 13 (+ control)

Pages used: camera/keys.md (Values, Several at once, Traps), soc/adc.md (register table, One reading), soc/clocks-power.md (clock gates: ADC is bit 29 of 0x8840; dividers), soc/registers.md (9170, 9174, 9178), camera/board.md (keys on ADC channel 3; PB1).

Programs:
- 10-keys-adc.S: reads channel 3 every 5 ms, prints each reading that moves by more than 3 counts. Works on the first run.
  Emulator, keys held one after another (--key T:NAME:0.4): UP 0x083 (table 132), DOWN 0x392 (921), PRINT 0x313 (791), M 0x2c1 (712), BACK 0x202 (514), SHUTTER 0x0fe (255), POWER 0x006 (take 15, mean 6), none 0x3ff. UP and BACK together 0x075 (117; table pair 116). All within the table's ranges.
- 11-keys-gate-closed.S (mistake: bit 29 of 0x8840 set): emulator logs "the ADC is used with its clock stopped (8840 bit 29 set): it does nothing", and the read returns 0 at once. No timeout, no error. The program prints 0x00000000 and nothing else, so a program that does not compare the result with what it expects is fooled.
- 12-keys-read-too-early.S (mistake: result read right after the start, no busy wait): the reading lags by one loop (about 5 ms), as adc.md says the result is the old one until the conversion ends. Emulator behaviour matches the reference.
- 13-keys-no-settle.S (mistake: channel 9 then channel 3 with no wait): adc.md says channel 3 read straight after channel 9 can be wrong. Emulator: no wrong value with the key held and bounce off. Every reading is 0x083 when UP is held (--key-bounce never). The gaps I first saw (0x3ff for 0.2 to 0.3 ms) are the emulator's key-bounce model (--key-bounce measured: presses opening again 0.20 to 0.26 ms after the press), not a settling effect. The control 13-keys-settle-control.S (same, with the wait) gives the same readings. So the emulator passes the settle mistake silently; this agrees with emu/README.md ("the last is not modelled").

Gaps and ambiguities (keys and ADC):
- adc.md, One reading, step 3: "Wait some microseconds after a change of channel" gives no time. I used 200 loop turns (about 11 us). The 14 us figure in the page is only in the text about measurements.
- adc.md, step 4: "it goes up a few instructions after the start": the number is not given. I waited 10 turns before polling bit 6 (no problem in the emulator, which raises bit 6 at once).
- Not stated anywhere: what the ladder's resistors are supplied from, and whether the camera's supplies must be on for the keys to read (adc.md says only "the full scale is probably the supply of the keys' resistors"). I ran the key programs from RAM, where the emulator leaves the supplies on, so this was not tested.
- keys.md "to tell one key" (within 29 of a value for 20 ms): I did not implement the 20 ms rule; the printed raw readings were enough.
- No gap found in the clock gate (bit 29, "0 to use it") or the divider (71 for 1 MHz): both worked on the first run.

## 2. SPI flash: program 14 (+ 15, 16 mistakes)

Pages used: soc/spi-flash.md (registers, Set-up, One command, key), camera/flash.md (identity, commands), soc/gpio.md (selector 5, 0x8100, 0x8380, 0x8040), soc/clocks-power.md (gates 0x8840 bit 20, 0x8844 bit 3; flash divider 0x924c).

Program 14-flash-id-read.S: set-up as spi-flash.md steps 1 to 4, identity 9f (three bytes), then 03 with address 0 and 512 bytes read into RAM at 0x2000. It worked on the first run, against the emulator's default flash (the stock flash, read through the chip, no file opened): identity 005e4015; first word 0x00020000, then 0x52444c42 ("BLDR" at offset 4), then 0x00050100 (the header's flags byte 0x0a = 05).
Against my own image (flash-good.bin): identity 005e4015, the 512 bytes read are byte-identical to the image's first sector (cmp), so both the byte order of the read and the 24-bit address are right.
With --flash-id 856015 the program reports 00856015 (the other camera's identity from flash.md).

Mistakes:
- 15-flash-no-pins.S: first version passed silently, because the RAM launch leaves 0x8344 selector 5 and PA8, PA10, PA11 routed (emu/README.md, "Launch state"). I then cleared the selector and the peripheral bits explicitly. Emulator: identity 00ffffff, read bytes ffffffff, no timed-out waits (the transfer "ends" at once), and the log says "the flash is used, but its pins are not routed (8344 field at bit 20 = 0, not 1): nothing reaches it". So a program that does not check its identity gets ff with no error.
- 16-flash-gate-closed.S (bit 20 of 0x8840 and bit 3 of 0x8844 set): identity 00ffffff, reads ffffffff, and 520 waits (every byte) timed out in my code (r13). Emulator log: "the flash SPI is used with its clock stopped (8840 bit 20 set): it does nothing". The bit 3 of 0x8844 has no log line of its own.

Gaps and ambiguities (flash):
- spi-flash.md, registers table, 0x9248: "cleared by the next start (I)". It is not said whether a start clears bit 0 at once, nor whether a program may poll bit 0 straight after writing 0x9244. The "One command" steps say "wait for bit 0", which is racy if the bit still shows the previous byte's done. My code polls straight after the start, and the emulator gave correct bytes; I did not check when the emulator clears bit 0 at the start. Not tried on a camera; the reference should say which.
- spi-flash.md, set-up step 4: "0x9248 = 0" and "0x9244 = 03ff0000" are written as set-up. The register table says 0x9248 is the done bit (read), so writing 0 to it is either a no-op or not allowed. The reference does not say which (it says the values work).
- spi-flash.md, step 2 and flash.md: PA10 is chip select (low selects) in flash.md; gpio.md selector 5 says choice 2 is "chip select PA9" (the second flash source). Both are consistent with boot.md, but a reader could take PA9 as the flash's chip select. I used PA10 high before selecting, as the set-up says.
- Not found in the reference: what the NOR chip does with the header's status and page commands (see device 3).

## 3. Boot image from flash: program 17 and the image

Pages used: soc/boot.md (The header; Code before the load; State when a program starts; Traps), soc/bootrom.md (start_from pseudo-code, "Flash", mode table), soc/programs.md (From the flash; A file for a program), camera/flash.md (What a flash must hold), camera/power.md ("Turning on").

Image layout used (scratch, by mkimg.py; header as boot.md "Here", with the differences listed):
- 0x000 00 00; 0x002 02 00; 0x004 "BLDR"; 0x009 01; 0x00a flags 0x04 (bit 2 = no sum over the sector; no code before the load, bit 0 clear); 0x020 load 0x400; 0x024 first sector 1; 0x028 sector count 21; 0x02c entry = the ELF entry (0x910, see the first failure below); 0x030 0; 0x034 0; 0x038 0; 0x039 0x08 (bit 7 clear: no CRC); 0x03a/0x03b 0; 0x03c..0x03f 0f c0 13 03; 0x040 5; 0x044 10 00 08 00; 0x048 03 02 00 00; 0x1fe 55 aa. The rest of the header zero.
- Sectors 1 to 21: the program, laid out as the ROM expects: code at 0x400, words at 0x2400, bytes at 0x2c00 (build.sh's offsets from ORIGIN 0x400: +0x2000 and +0x2800). A flat blob of 21 x 512 bytes, loaded to 0x400.
- Flash: the image padded with 0xff to 2 MiB. Card: the same, not padded.

Results:
- Flash, no program, --flash flash-good.bin: boots at once ("start-up source 5, the flash"), the program prints its line at 0.0003 s.
- Flash, flags 0x00 with the sector sum fixed in byte 0x00b (which the ROM does not read): boots. The reference's sum rule is correct (bootrom.md: `!(h[10] & 4) && sum != 0 -> goto next`).
- Flash, flags 0x00 with the sum wrong: rejected; the ROM goes to 4, 3, 2 (card: none), then 1, the USB loader (emulator waits there). As boot.md says.
- Flash, CRC bit 7 of 0x039 set, low word 0 (a CRC that is wrong): rejected; as boot.md says.
- Flash, CRC bit 7 set, low word 0xffff: BOOTS. The emulator's CRC register 0x9260 reads back what was written (0xffff) because the emulator does not compute a CRC (that is what the reference's "How the CRC-16 is computed is not known" leaves open). So the emulator accepts this header for the wrong reason. A real camera may reject it.
- Card (--no-flash --sd card-good.img), header in sector 0: sources 5, 4, 3 then 2 (card): program prints at 0.0075 s.
- Card, header in sector 1 (sector 0 zeros): refused, the USB loader is reached (as the reference says: sector 0 or a partition's first sector).
- Card, MBR in sector 0 with one partition (type 0c) starting at LBA 2048, header and program at 2048: found through the partition, program runs. The emu/README.md's note that such an image "hangs" was not reproduced with this layout.
- Valid flash and valid card together: the flash starts; the card is not read (as boot.md says).
- No DestBin.bin was created anywhere.

Mistake I made (first run, not a planned test): the header's entry (0x02c) was 0x400, the first routine of the library (uart_puts-style code, which ends with l.jr r9), not _start. The program returned to the ROM at once; the ROM then went round the sources again and again: the same source 5 every 2 ms, reading 199 MB from the flash, and never stopped. The reference says that a program entered by the ROM that returns "hands the ROM its next step: 6 goes on to the next source". It does not say what happens for any other value in r11 (here it was not 6), and the emulator retries the same source forever. Worth a sentence in boot.md.

Gaps and ambiguities (boot and header):
- boot.md, header: the table gives the status and page commands 0f c0 13 03 for "this camera's flash", i.e. "read status" with 0x0f and "read page (NAND)" with 0x13. flash.md says this chip's status command is 05 and it is NOR. bootrom.md (flash_start) shows the ROM always sends 0f and then 13 (nand_page) for a NOR chip. Nothing in the reference says what a NOR chip does with 0f or 13. In the emulator, 0f is "not modelled" (answered ff, which the ROM reads as busy), and the ROM continues to the read anyway. The reference should say that these two commands are ignored or what they cost.
- boot.md, header 0x030: "a CRC-16 of what was loaded" with no polynomial, initial value or byte order, and the register 0x9260 is described only as "a 16-bit check value (a CRC, I)". A flash header with bit 7 of 0x039 set cannot be written from the reference alone.
- boot.md, header 0x009: "the offsets below are for 1" is not clear; bootrom.md has `f = h + (h[9] + 1) * 16` which settles it (value 1 gives 0x20).
- boot.md, header: the entry field 0x02c is "address to enter": it must be the program's entry point (here _start), not the load address. The page does not say so; a first word of the program that is not the entry is what made the program return.
- The flags: 0x00a bit 0 means "call the code at 0x4c before loading". My image does not use it (bit 0 = 0). The stock header has 05; I used 04 because bit 0 would call code at 0x4c that I did not write.
- programs.md, "From the flash": does not say the entry must be the ELF's _start, nor how a program lays out its data for a single contiguous load (I used the build.sh offsets: one blob, data at 0x2000 and 0x2800 from the load address, all in one header piece). The layout is inferable but not written.
- Not checked: whether the header's program sectors may be more than one piece (boot.md says one piece); I used one.

Emulator behaviour seen (boot):
- A flash with no valid header: sources 5, 4, 3, 2, 1 in order (card none), USB loader waits.
- --dump ADDR:LEN:FILE: LEN is read as HEX (--dump 2000:200:file wrote 512 bytes). emu/README.md says "(memory at the end, hex)" and the environment variable's LEN is decimal; the help line says ADDR (hex) only. The README should say that LEN is hex for --dump.

## 4. Card boot: program 17 on a card image

Pages used: soc/boot.md (sources, header, "The ROM's sources": header at sector 0 or the first sector of a partition; card divider from the header's 0x040), soc/programs.md ("From a memory card"), soc/sd.md not needed (the card's own registers were not used by my program).

Results: card-good.img (raw, header in sector 0, no partition table), --no-flash --sd: works, as above. The ROM's card routine uses the header's divider (0x040 = 5 into 0x9888) and the card's identification at 239 (registers.md); I did not check either.

Gaps: programs.md says the card case is "read in the ROM's code (F), not seen on a camera". My card runs are in the emulator only. The reference says a card's header "does not set the CRC" (bootrom.md: a card never sets bit 7 of mode), and the card's program is not checked; I did not test a CRC on a card.

## Emulator problems found in this group (summary)

1. CRC register 0x9260: stored as written, so any flash header with bit 7 of 0x039 set is accepted if its low word is 0xffff and refused otherwise. Silent. (boot)
2. A RAM launch leaves the flash selector (0x8344) and the pins routed; a "pins not set up" mistake therefore does nothing unless cleared by the program. Silent in the emulator's launch state. (flash)
3. Unrouted pins and stopped clocks make the flash read ff without any error to the program; the emulator logs them, the program does not see them. (flash)
4. The ADC with its gate closed returns 0 silently (the log line exists). (keys)
5. --dump LEN is hexadecimal (see above); the README is ambiguous.
6. The emulator's keys-bounce model (default "measured", 1 in 27 presses) gives brief 0x3ff gaps 0.2 to 0.3 ms after a press: a program reading fast would see a fake release. (keys; emu/README.md documents it as invented.)
7. "SPI flash command 0f is not modelled" and "command ff": the emulator logs them at each boot, answers ff; harmless for the ROM, but it means the header's status command is not checked by the emulator.

## Not tried, and why

- Writing the flash (forbidden; the guard would refuse it anyway). No 06, 02, 20, d8, c7 command was sent.
- Keys with POWER held at start (the reference says POWER held is the way off; not needed for the readings).
- 0x9248 done-bit race (the reference's ambiguity): would need a timing mistake with the emulator's timing, which the emulator does not model in detail. Not tried.
- Keys: the "one key at a time for 20 ms" rule; three-key combinations (the table covers pairs; I checked one pair).
- Flash: the DMA mode (0x9000 bit 1), the key (bit 5 of 0x9000), the 2-line modes of the header's 0x039 bits 1:0. Not needed for the task.
- Card: the card's own registers (sd.md), an SDHC/SD-1 difference, the partition type field, writes to the card (not asked).
- The flash's CRC: its polynomial is not in the reference, so no program could be built to test it.
- Power chip: programs 17 used the harness's pm_on as is; I did not check what each step does on its own (that is the other group's).
