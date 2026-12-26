Group sd-watchdog-exceptions (programs 20-29), notes

Method: the reference only (docs/hardware/, emu/README.md, the harness in reference-check/tests/). The emulator's option list was read by running vpcemu with no arguments: that started the stock firmware from dumps/ (the emulator loads it; I did not open dumps/). I also grepped docs/hardware/soc/bootrom.md and registers.md for the SD register lines; the grep showed the ROM's card code (0x9880 bit 4, divider 7, long replies at 0x4ff0). I used the ROM's code for nothing I wrote, but I saw it, so treat the SD gaps below with that in mind.

Files
- reference-check/tests/20-sd-read.S ... 29-exc-bus.S (plus lib/sdwd-sd.inc, my helpers: SD command, read, write, init, show)
- 22-sd-no-gate.S, 23-sd-no-pins.S, 24-sd-no-ctl.S: the SD set-up with one step left out (mistake tests)
- Card images in /tmp/claude-0/s/542776341909/scratchpad/sdwd/ (card.img: 1 MiB, sector 0 byte k = 3k+1, other sectors 5i+7k).
- Build: harness build.sh works for 20-27. 28 and 29 need their vector stubs at 0x20/0x70, which build.sh does not place (it only places .vec at 0x50); I used a copy of build.sh with a .vecx section at 0 (scratchpad/sdwd/rbuild.sh). Stated as a harness gap.

== 1. SD card (sd.md; gpio.md selector 7; board.md pins; clocks-power.md gate and divider; registers.md 0x9880 to 0x989c)

Programs
- 20-sd-read: set-up (sd.md), CMD0, 8, 55/41 loop, 2, 3, 9, 7, 16; reads sector 0 to 0x3000; prints the first 16 bytes; checks all 512 bytes. Also prints the first CSD word (0x2000).
  First run: PASS. Init 0, read 0. Bytes 01 04 07 0a ... as the image. CSD word 0 = 400e0032. Emulator log: 10 commands, 1 block read.
- 21-sd-write: as 20, then writes sector 3 (byte k = 11k + 0x40) following sd.md "Writing" literally (command, then DMA, wait bit 15, check 22:21, set bit 1, wait bit 20), reads it back.
  First run: FAIL. Write status 4 (bit 15 never set within the wait limit). Emulator: CMD24 answered (status 0x900), no data done, no block written. The image was not changed.
  Further tries (scratch programs, not kept): the 16 orders of {DMA address/length before the command, bit 4 written, bit 1 set before the wait, bit 1 set before the command}: all 16 timed out. Also bit 1 cleared before the command (the literal one, first version): timed out. So in the emulator I could not get one sector written. Whether the emulator or the reference is wrong, I cannot say from here: the write model is "invented" (emu/README.md, SD card row).
- 22-sd-no-gate (mistake: bit 22 of 0x8840 left set): emulator passed silently, and read sector 0 correctly (PASS). Reference says a block with its clock stopped does not react. The emulator does not model the gate for the SD block.
- 23-sd-no-pins (mistake: selector 7 and PA0-PA2 not set up): emulator passed silently (PASS). The emulator does not judge pins (its README: "Not judged: a pin's direction"), so this proves nothing about the pins.
- 24-sd-no-ctl (mistake: bit 0 of 0x9880 left clear): emulator answered "no reply" (bit 19) for CMD0 and CMD8; my code reported init step 1 and read status 1, no hang, FAIL with the data. This path worked as the page describes.
- Card pulled out (--sd-eject 0.00005 on 20): no hang; init step 1, read status 1. Every wait had a limit; this was fine.

Gaps, ambiguities and errors (sd.md unless said)
G1. Pins: the page does not say which of PA0, PA1, PA2 is the clock, the command or the data line. It says "PA2 output, PA1 input" and "PA2 must be a low output". PA0's direction is not given. I set PA0 as an output (assumed clock). board.md has the same gap. (Also: gpio.md says the block does not set direction for a peripheral pin, which makes a bidirectional command line impossible to describe with one direction. Not resolved.)
G2. The set-up list does not say to set bit 1 of 0x8380 ("in use"). gpio.md says it must be set for a peripheral pin. I followed gpio.md.
G3. Bit 12 of 0x9280 is "one bit for each of the same users?" in registers.md (F, ?). sd.md only says to set it. Meaning unknown; I set it.
G4. Bit 4 of 0x9880 is not in the register table of sd.md, though the ROM's code (seen by my grep, see above) sets it before each command. Not in sd.md at all.
G5. Writing (the main gap): "then the DMA" gives no address, length or start bit for the data; sd.md says to write bit 4 for reading, not for writing. It does not say the state of bit 1 while the command is sent (send is needed for a write, but the text then says "set bit 1" after the DMA). The order given cannot be followed to a completed write in the emulator (see above). The page's writing section has no tag of evidence (M or F) and no O/M note on the order, unlike the reading section.
G6. Bit 19 (no reply): how it is cleared is not said. I acknowledged bit 17 as well and treated bit 19 as status.
G7. "Clear only the one meant, by writing 0 for the other" (events register 0x9884): not clear whether writing a command kind (for example 1) to 0x9884 also drops a pending bit 4 receive or the data acknowledge. I wrote the kind with the other bits 0.
G8. Long replies: "address of long replies, 0x988c = 2000" is given, but not the byte order of the 16 bytes. I printed the first word and read 400e0032 (CSD, first byte 0x40 = CSD version 2): consistent with the emulator's model, which is invented.
G9. Initialisation: the page says "as the SD specification has it" (G, M). It does not give the arguments: I used 0x1aa for CMD8, 0x40ff8000 for ACMD41 (SD specification values), the RCA from CMD3, 512 for CMD16. Waiting after power (74 clocks) and the number of ACMD41 tries are not given: I used 5000 turns and 100 tries.
G10. Speed: "6 for high speed" with no argument or bus-width step given. Not tried (not needed for 20/21).
G11. Addressing: the page does not say that block numbers are the argument of CMD17/24 for an SDHC card (I used the block number; the emulator's card is SDHC and reports CSD version 2).
G12. The reading section says drop the buffer's cache lines (0x1814 style) but gives no cache step for on-chip RAM; cpu.md says on-chip RAM is not cached, so I used 0x3000 (on-chip) and skipped it. A buffer in the RAM chip would need the cache steps; not tried.
G13. Divider: 239 gives 600 kHz as the page says. The high-speed divider (0x9888 = 5 or so) was not tried.

Emulator behaviour seen (SD)
- Commands and the reply values are as the page describes (CMD8 echoes 1aa, ACMD41 with bit 31 after one try, CID/CSD long replies at 0x2000, CMD7 with R1b).
- No write completes (see 21).
- Gate closed: no effect (22). Pins not set: no effect (23). Controller off: no reply, detected (24).

== 2. Watchdog (clocks-power.md, "Watchdog"; registers.md 0x880c)

Programs
- 25-watchdog-feed: started with 0x50004 (time 4), fed every 100 ms for 3 s, then stopped with 0x5500. First run: PASS. "Camera still running" after 3 s; no reset.
  Register reads: after the start 0x1c; after the stop 0x0.
- 26-watchdog-expire: started with 0x50004, not fed, 3 s. First run: the emulator stopped at 0.4596 s: "watchdog expired: selector 4 (0.46 s)". The page's 0.46 s agrees. Run with --restart: the emulator stopped anyway ("the camera would restart here"); no restart.
- 27-watchdog-short: time 0, not fed, 3 s. The emulator: "selector 0: its period was never measured, so it does not expire here": ran for 4 s. The page says 0 to 3 are "shorter, not timed"; it does not say whether they expire.
- Extra (not numbered): a RAM program that does not stop the watchdog expired at 1.8176 s with selector 5: matches boot.md's "running, time 5: 1.8 s" for the state a program inherits.
- Extra (not numbered): writing 0x39 to 0x880c with --restart: "restarting from the flash" and the BootROM ran. So with --restart a program-requested reset restarts; an expiry does not.

Gaps and errors (clocks-power.md, Watchdog; registers.md 0x880c)
W1. Reads of 0x880c: the page says the read gives 1d "whatever had been written" (M), then says "bit 4 it runs". The emulator read 0x1c after 0x50004 and 0 after 0x5500. A read of 1d after a stop contradicts "bit 4 it runs" if 1d is right. The page should say what the read shows after a stop.
W2. What a reset does: the page says a watchdog that runs out "resets the chip" (same as 0x39), but the emulator restarts only for 0x39 under --restart. The page does not say whether expiry and 0x39 are the same reset (which the reset list in the same page suggests). Conflict between reference and emulator, or a missing sentence.
W3. Times 0 to 3: "shorter, not timed". No value and no statement that they do or do not expire.
W4. The page's time for n=4 (0.46 s) matched the emulator and no test on the camera was possible here.

== 3. Exceptions (cpu.md, "Exceptions", "Registers", status register 0x0018; interrupts.md for the entry)

Programs
- 28-exc-illegal: l.adrp, vector 0x70 from base 0x0050 = 0 with bit 14 of 0x0018 set. The stub is `l.j` at 0x70. The handler prints 0x0040 and the address of the l.adrp, adds 4 to 0x0040 and returns with l.rfe. First run: PASS. Output: 0x0040 = address of the l.adrp; the program continued after it. The emulator logged "EXCEPTION 0x70 (illegal instruction (l.adrp)), address <the l.adrp>".
- 29-exc-bus: read of SPR 0x0003, vector 0x20 from the same base. The handler prints 0x0040 and the address of the read; it moved 0x0040 on only if it named the read. First run: PASS. The emulator: "read of SPR 0003: 65803200, then vector 0x20"; 0x0040 = read + 4, i.e. the next instruction.

Mistake tests (scratch copies, not kept)
- 28 without the "add 4": the emulator loops on the l.adrp for ever (99,926 handler entries in 1 s; it does not stop). The page says l.rfe would run it again; it does not say the camera loops.
- 28 with bit 14 of 0x0018 cleared: the emulator still ran the handler at base 0x70. The page says the base is used only with bit 14 set, else the BootROM's vectors at 0x100000 (so this should have gone to the BootROM's handler). Conflict: the emulator ignores bit 14 for exceptions, or the page is wrong for exceptions (it is right for interrupts per interrupts.md: "Without bit 14 the first interrupt goes to the BootROM").

Gaps (cpu.md)
E1. The page says reads that do not exist give 65803200 and vector 0x20 (M). registers.md lists 0000, 0001, 0002 as "Seen 65803200" with no statement of a fault, and no statement which numbers fault. The emulator README says 1 and 3 fault. A reader cannot tell from the page which reads fault. I used 0x0003 (not in the register list).
E2. The address saved for the bus error: the page says "whether 0x0040 names that instruction or the next was not written down". The emulator gives the next one. Not confirmed on a camera.
E3. Whether l.rfe restores r3..r8 for these vectors: not stated (interrupts.md says the hardware gives back none for 0x50 and some for 0x80). I saved and restored every register the handler used.
E4. Vector stubs: "write the handler's words into memory at run time" is the only way given for 0x20/0x70 with the harness's build; the page does not say the stub can be a jump (l.j is PC-relative, so the stub must be placed at its address, not copied elsewhere). Harness gap, not a page error.

== Emulator problems seen (short list)
1. SD write never completes (21 and the 16-order grid). The model is invented, but the reference's write order gives no data done.
2. SD clock gate and pins are not modelled: a closed gate passes silently (22).
3. Exceptions ignore bit 14 of 0x0018 (28 variant), contrary to cpu.md.
4. Watchdog expiry with --restart does not restart, but 0x39 with --restart does; the reference says both are resets.
5. Reads of 0x880c: 0x1c after a start, 0 after a stop: the page says 1d whatever.
6. A bare `vpcemu` run started the stock firmware from dumps/ (it is the emulator's default); noisy log of unmodelled SPRs in every run.

== Not tried, and why
- Four-line SD mode (bit 2 of 0x9880): the page says never, and it drives motor pins on the camera.
- Multi-block reads (18, 12), CMD6 high speed, and the card's busy/stall/fail options (--sd-busy, --sd-stall, --sd-fail): not needed for the page's basic steps.
- Watchdog times 5 to 7 (7 and 29 s): time taken, and the 0.46 s and 1.8 s cases already matched the page.
- Watchdog times 0 to 3 in detail: the page gives no value.
- Interrupts with exceptions, the vector 0x80 path and the 0x30/0x40 page faults: not in my list.
- Anything on the camera: none here, as instructed.
