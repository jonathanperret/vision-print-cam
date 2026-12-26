# Reference check, group picture-sound (programs 30 to 36)

Pages read: docs/hardware/ only (README, soc/display.md, soc/copy.md, soc/audio.md, soc/registers.md,
soc/clocks-power.md, soc/interrupts.md, soc/cpu.md, soc/memory-map.md, soc/overview.md, camera/screen.md,
camera/power.md, camera/board.md, soc/bootrom.md where it names channel 0), emu/README.md (options via --help),
and the harness (build.sh, run.sh, lib/vpc.inc, ram.inc, pm.inc, panel.inc, 04-screen-frame.S).

One slip, reported openly: my first run of `vpcemu` with no arguments started the emulator on its defaults,
which load dumps/bootrom.bin and dumps/stock-flash.bin. I did not open or disassemble dumps/ myself, but the
emulator read those files. I used `--help` for the options list from then on. No other file outside the
allowed set was read.

Harness notes: every program is built and run with build.sh / run.sh at 0x400. Screenshots and dumps went to the
scratchpad. A `--pc-trace` run was too slow and was stopped.

---

## 30 overlay: overlay 0 alone (display.md "Overlays", "Alone, without the main picture")

Program: 30-overlay.S. Palette written at 0x50000 (256 words), 64 x 48 pixels at 0x02104000, placed at
x = 128, y = 96 (0xc840 = 0x00600080, size 0xc83c = 0x002f003f, length 0xc848 = 0xbff, options 0xc85c = 0),
0xc818 = 0x52082 (main picture off, overlay 0 on, scaler on, RGB565). Frame steps as display.md "Sending a frame".

- Worked first run: yes. Screenshot shows a 64 x 48 block with red, green, blue; index 0 column clear.
- Pages used: display.md (Overlays table, Sending a frame, set-up), screen.md (commands), cpu.md (cache clean).
- Gaps and ambiguities:
  - display.md "Palette" row says the palette is at 0x50000, but memory-map.md lists overlay palettes at
    "0x000507de…", "probably" (F I). The two pages disagree. display.md says M. I used 0x50000; it worked.
  - display.md does not say what happens with the overlay bit off and nothing else on: with bit 0 off and
    bits 1 and 2 off, the frame never finished (0xc80c bit 0 never set). Not stated anywhere.
  - Overlay data alignment is not stated (I used 0x02104000, a multiple of 16).
  - Options register 0xc85c: written 0; "2f of them used" is not explained.
  - The overlay palette's memory: "plain memory" but no statement whether the CPU needs the data cache
    cleaned for the palette (I cleaned it; no test showed the need).
- Assumptions: opacity 31 = opaque, 0 = clear (byte 2 of the palette word); a 1-byte index 0 is clear.
- Mistake tests (emulator):
  - Compositor gate 0x8840 bit 7 closed before the frame: frame never finished; program's 2 s limit reported it.
    Emulator printed no warning about the closed gate.
  - Overlay placed at x = 288 (partly past the right edge): lines wrap, red stripes in the right 32 pixels, rest
    missing. Consistent with display.md "It has to lie inside", but no message from the emulator.
  - Pixels not cleaned from the data cache, run with --cache-contents and the data cache on: the compositor read
    stale RAM and showed a white block instead (reference's cache rule shown). Without --cache-contents the
    emulator shows the right picture: the plain run does not model the cache, so use --cache-contents to see
    cache effects.
  - Overlay bit 1 of 0xc818 left off: frame never finished, no message (see gap above).

## 31 rotation engine (copy.md "Rotation engine")

Program: 31-rotate.S. 16 x 8 luma source at 0x02108000 (pitch 64), destination 0x0210a000 (pitch 32), one plane
(0x898c = 3), 0x89a0 = 0x0007000f, 0x89a4 = 0x00080010, gate 0x8844 bit 2 cleared, data cache on, source cleaned,
destination cleaned before and dropped after. Checked: result[r][c] = source[c][15 - r], 128 bytes.

- Worked first run: yes, 0 of 128 wrong (plain and --cache-contents).
- Pages used: copy.md, clocks-power.md (gates), cpu.md (clean/drop registers), registers.md.
- Gaps and ambiguities:
  - 0x898c "= 1" in step 1 and "bit 31: it goes": it is not stated whether writing 1 starts it or whether
    bit 31 is set separately. I used 0x3 for one plane, then set bit 31 as a separate write.
  - Step 1 says "0x898c = 1" and bit 1 means one plane; whether bit 0 is "on" is inferred.
  - 0x8994 (chroma source) when in one-plane mode: not stated whether it is ignored.
  - "0x89a4: destination << 16, source": which pitch is which is stated only in words; I read it as the
    destination pitch in the high half. It worked.
  - Direction: "always a quarter to the left" is stated; my check of that rule passed.
- Mistake tests:
  - Gate 0x8844 bit 2 set (closed), forced with SETBITS: engine never finished (0x89a8 bit 0 never set).
    Emulator printed nothing about the closed gate.
    NOTE: my first variant only deleted the opening line; the emulator's gates are open from reset (0x8844 = 0 at
    start in the emulator), so that variant proved nothing. Reference does not say what 0x8844 holds at reset
    (registers.md: "Seen" is "–").
  - Source not cleaned, --cache-contents: 127 of 128 bytes wrong (engine read stale RAM).
  - One-plane bit left at NV21 (0x898c = 1): 64 bytes wrong (chroma writes overwrite the luma result).
  - Width and height swapped in 0x89a0: all 128 wrong.

## 32 packer at 0xd000 (copy.md "Block at 0xd000")

Program: 32-packer.S. Source 268 words at 0x02108000: 256 x f9f9f9f9, 11223344, 55555555, 10 x 7e7e7e7e.
Destination 0x0210c000. Result as the emulator wrote it: ff03f9ff... in memory order, i.e. words read with
l.lwz: fff903ff, 11223344, 55555555, ff7e0027 (little endian chip). Four words written. Matches copy.md.

- Worked first run: after one fix of my own (I first expected the big-endian word values; the chip is
  little endian, cpu.md "Byte order" row and overview.md). With the little-endian expectation, 0 wrong.
- Pages used: copy.md, clocks-power.md (gate 0x8844 bit 1), cpu.md, registers.md.
- Gaps and ambiguities:
  - copy.md step 1 says "0xd018 = 1" and step 3 says "bit 1 of 0xd018: it goes". Bit 0's meaning is not stated;
    I wrote 1 then set bit 1.
  - Step 4: "wait for bit 0 or 1 of 0xd014" does not say which one means done. I assumed bit 0 = done,
    bit 1 = failure (F in the page). The failure path was observed (see below).
  - Byte order of the packed word is not stated in the page, only as "ff 03 f9 ff". It matches memory order
    on the little-endian chip. copy.md should say memory order.
  - Reading backwards: "the address of the last one to read backwards" is stated, but the page does not say that
    the bytes inside each word are also reversed. The emulator reverses them (0x11223344 comes out as 0x44332211).
  - "Runs were seen from 20 bytes on": not a rule; I used 40 bytes.
  - Room (0xd010) in words: no statement of what happens when it is too small.
- Mistake tests:
  - Gate 0x8844 bit 1 set: block never finished. Silent.
  - Source not cleaned, --cache-contents: 268 words written, not packed, garbage. Plain run: correct.
  - Reverse bit set with the start address left at the first word: 268 words written, not packed (garbage read
    backwards from below the source). Correct reverse (start at last word, 0x0210842c): correct except the
    within-word byte reversal above.
  - Room of 2 words: the failure bit (1 of 0xd014) was set; program reported it. Silent in the emulator.

## 33 memory copy channels 0x8900, 0x8910, 0x8920 (copy.md "Memory copy")

Program: 33-copy.S. Each channel copies 256 bytes of its own pattern from RAM to RAM, destination dropped after.
Then channel 0 with the BootROM (0x00100000) as source.

- Worked first run: yes. All three channels 0 of 256 bytes wrong.
- Pages used: copy.md, registers.md (8900, 8904, 8908, 890c, "+0x10 per channel"), bootrom.md ("copy channel 0"),
  memory-map.md (channels cannot read the ROM), clocks-power.md (no gate bit listed for the copy channels).
- Gaps and ambiguities:
  - copy.md step 1 says "0x8900 + 10 n", which for n = 1 is 0x890a. The three channels are at 0x8910 and 0x8920
    (registers.md, copy.md opening line). The "10 n" must be 0x10 n. Error in copy.md.
  - "Channel 2": copy.md says only "three equal channels" and "the ROM uses them too". bootrom.md says the ROM uses
    channel 0. Nothing is said about channel 2 beyond being equal. Channel 2 worked as the others.
  - Channels: no clock gate bit for the copy channels in clocks-power.md (the gate table lists the other blocks).
    The channels worked without any gate write; the page should say whether they have one.
  - BootROM source: copy.md and memory-map.md say the channels cannot read the ROM, but not what the channel does.
    The emulator says "it never ends, as on the camera with the BootROM as the source"; the done bit never set
    (my program's timeout handled it only in copy_chan's return, which I did not print for this case).
    The destination stayed 0xee.
  - Step 4 "wait for bit 1 of the control": the BootROM also writes 8 after (acknowledge). Done here too.
  - No statement on alignment or the longest length, as the page says.
- Mistake tests:
  - Decimal spacing (0x8900 + 10 n, with n = 1 giving 0x890a): emulator reports "a length is written while the
    channel is off (bit 0 of its control): nothing is copied", then my timeout printed. Caught, with a message.
  - Source not cleaned, --cache-contents: copies still correct (0 wrong). The copy channel saw the CPU's writes
    without the clean. This differs from the rotation engine and the packer (they saw stale RAM). Inconsistent.
  - Destination not dropped, --cache-contents: still 0 wrong. The CPU read the copied bytes without a drop. The
    reference's rule (drop after) is not shown by the emulator. Could be a modelling gap; see emulator problems.

## 34 tearing line (display.md "Tearing, or when to send"; screen.md "Timing")

Program: 34-tearing.S. Panel set up as in 04 (pm_on, panel_reset, panel_init, panel_init_commands, which includes
command 35 00). Then 0xa800 = 0x31, 0xc800 = 3, event 4 cleared (0xa804 = 0x00901000), 31 events waited for
by polling bit 4 of 0xa804 and each time-stamped with timer 0 (0x9804 & 0x3fff), each acknowledged by 0x1000.

- Result, default period: 30 intervals all 624 ticks (19.04 ms) except one 286-tick interval at the very start
  (the first event came 8.7 ms before the second). Sum of intervals 0x47ce; the 624 ticks are 0x270.
  Counter wrap across 0x3fff handled.
- Result with --te-ms 20: intervals 655 to 656 ticks (about 20 ms), as asked. Works.
- Result with --te-ms 25 and 30: only two events, then nothing for the timeout. The second event always came about
  320 ticks (9.8 ms) after the first, whatever the period. The program's timeout path ran, but its message was lost
  (see emulator problems). Not explained.
- Pages used: display.md (tearing steps, set-up step 2 for PE3), screen.md (Commands used, Timing), clocks-power.md,
  registers.md (a800, a804), interrupts.md (line 4).
- Gaps and ambiguities:
  - display.md step 3 writes 0xa800 = 33 (adds bit 1, which the register table does not name). It is not described.
  - "0xa804 = 00901000" to clear event 4: this also sets bit 20 (interrupt enable for line 4). The reference does not
    say whether writing 0 to a "16 + n" bit clears its enable or leaves it. I used the value as written.
  - PE3 as the tearing input is given in display.md set-up step 2 and camera/board.md; no note on what the line's
    level or polarity is (the screen.md pulse is high 1.0 to 1.3 ms, not sampled from PE3).
  - "Wait for bit 4, at most 40 ms" is fine, but the first-event behaviour (the 286-tick interval) is unexplained.
- Mistake tests:
  - Command 35 removed from the panel commands (tearing line not turned on): no events at all. Emulator silent.
  - 0xa800 bit 5 left off (0x11 instead of 0x31): no events at all. Emulator silent.
  - PE3 changed back to a plain pin (CLRBITS 0x8390 bit 3 and 0x8110 bit 3): events still come. The emulator does not
    check the pin's peripheral setting for the tearing line. Silent pass.

## 35 loudspeaker (audio.md "Start", "Playing")

Program: 35-sound-out.S. 3200 samples (0.2 s) at 16 kHz, rate field 6 in register 0 (value 0x61), volume 0x4000,
400 Hz square of signed halfwords, +/-0x4000, first sample in the low half of a word, samples at 0x02120000.
Run with --wav FILE.

- Worked first run: yes, after one slip (register 10 value written as a 32-bit movhi/ori pair, corrected to
  a plain ori).
- Output (checked with a script on the WAV): mono, 16-bit, 16 kHz (RIFF header); 3200 non-zero samples; values
  -16384 and +16384; half-periods 20 samples throughout, so 400 Hz. The first non-zero sample is at index 137
  (about 8.6 ms after the start); audio.md says the first milliseconds hold a step from the analog part.
- Pages used: audio.md (Start, Playing), interrupts.md (mask = clear the line's bit in 0x4800), clocks-power.md
  (sound gates 24 and 30, divider 0x884c 27:24 = b), registers.md (8874, 8870, 9140 to 9158, 915c).
- Gaps and ambiguities:
  - Sample format: no statement anywhere in docs/hardware whether the DAC takes signed or unsigned (offset binary)
    16-bit samples, nor which half of a word is the first sample. I assumed signed, low half first. The emulator
    accepted it.
  - audio.md intro says rates 8, 16 and 32 kHz were "measured on the camera (M)", but the rate list (line 18) says
    the values for 2, 6, 10 were "measured (O)", meaning on other cameras. The two statements disagree on provenance.
  - "Mask lines 6 and 18": audio.md does not say how; interrupts.md says bit n of 0x4800 turns line n on, so masking
    = clearing. I did this.
  - "0x8874 = 200" in Start overwrites the whole register; 0x8874 bit 9 "set with sound" is not used in the steps.
  - "Clear bit 8 of 0x8870" in Playing step 2 is not in the Start list; it is done in my program.
  - Block of samples: "0x9144 = samples / 2 - 1" (words) is consistent with two samples a word, but the page
    does not say so.
  - Codec registers 10..14 meanings are unknown (? in the page); I wrote the values as given.
- Not tried: a second block while one plays (the reference says it works), the end flag (bit 2 of 0x9150) was
  seen set.

## 36 microphone (audio.md "Recording"; power.md step 10)

Program: 36-mic.S. Analog stage from power.md step 10 (0x886c |= 0x1000, then |= 0x381f). Rate 16 kHz (0x9100
0x174000), gain 5 (0x9110 0x780a0005), one block of 1024 samples to 0x02130000 (0x910c = 511), wait for the block
full (bit 0 of 0x9114).

- Worked first run: yes. Block full at about 65 ms. Analysis: 1024 halfwords; 480 with the top bit set, 64 zero,
  min 0, max 0xfc18. The words in RAM: e890e4a8 f060ec78 f830f448 0000fc18 07d003e8 0fa00bb8 17701388 1f401b58;
  the last ones are a ramp 1000, 2000, … 8000 in memory order (lower halfword first, consistent with the
  little-endian chip).
- Pages used: audio.md (Recording), power.md (step 10), registers.md (9100 to 9120, 9114).
- Gaps and ambiguities:
  - The microphone's data format is not described in docs/hardware. Missing: signed or unsigned, which bits of
    the 16 are used (the gain may change the top bits), which half of a word is first, whether the 16 bits are
    sign-extended. The only hint is the intro's "16 bits, one channel".
  - The analog step conflicts: audio.md says "set 1000, then 3c1f" in 0x886c; power.md step 10 says "set bit 12; then
    set 381f (not bit 10)". 3c1f has bit 10 (the screen's reset line). Two pages give different values for the same
    register.
  - "0x9114 = 40000000" then "bit 31 of 0x9114: set" then "wait for its bit 2": the order of these writes is given
    but the meaning of bits 30 and 31 in 0x9114 is not.
  - "Give a block" acknowledgement: "0x9114 = 200 keeps bits 17:16" implies writes are read-modify-write; the page
    does not say so.
  - No statement of what the microphone does when no block is given in time beyond "the DMA stops".
- Mistake tests:
  - Analog stage (0x886c writes) left out: identical output to the correct run. The emulator does not model
    the analog stage for the microphone. Silent.
  - audio.md's 3c1f in place of 381f (sets bit 10, the screen reset): identical output. Silent. The emulator did not
    show a screen reset effect because no panel was used; the reference's warning was not tested for its real effect.
- Not tried: the second block (half full, bit 1), two blocks at once, the gains other than 5.

---

## Summary of top reference gaps (for the lead)

1. copy.md "Channel n: 0x8900 + 10 n": wrong spacing, should be 0x10 n (registers.md and the three channel
   addresses are 0x8900, 0x8910, 0x8920).
2. audio.md "Recording" step: "3c1f" in 0x886c versus power.md step 10 "381f (not bit 10)". The audio value sets the
   screen reset bit.
3. Codec and microphone sample format (signed or offset, which halves, which bits): stated nowhere for audio.md.
4. display.md palette address 0x50000 (M) versus memory-map.md "0x000507de… probably": the memory-map row is wrong or
   unclear.
5. copy.md packer: byte order of the packed words and the "bit 0 or 1 of 0xd014" done/failure choice unstated; read
   backwards also reverses bytes within words (observed, not stated).

Also: display.md and copy.md link to re/ files for their "Sources" (outside docs/hardware). The reference should
stand without them.

## Top emulator problems

1. The UART drops a final line that has no newline (observed: "tear: no event after 31 intervals, index" never
   appeared; the same message with "\n" appears). Test output can be lost silently.
2. Clock gates: a closed gate silently stops the block (compositor, rotation, packer), with no message. Gates are open
   at reset in the emulator (0x8844 = 0 when first read or written), so a program that forgets to open a gate in the
   emulator is not caught for the default case. The reference does not say the reset state.
3. Copy channels read CPU-written RAM without a clean (no stale data), unlike the rotation engine, the packer and the
   compositor. Destination not dropped: no stale CPU read seen. Cache modelling for the CPU side of copies is inconsistent
   with the other blocks, or not modelled.
4. --te-ms 25 and 30: only two events, then none, though 20 ms works. Unexplained.
5. The microphone's analog-stage bit has no effect in the emulator (and PE3's pin setting has no effect on the tearing
   line). Pin and analog mistakes are not caught.

## Not tried, and why

- Compositor overlay 1 and the gamma tables: not in my list.
- Rate changes for sound other than 16 kHz; sound at 8 and 32 kHz: time.
- The microphone's second block and its status transitions.
- Tearing with a frame sent in the panel's order (the page's full procedure): the list asked for timing the event only.
- Timing of a copy or a packer run: the list asked for results, not speed.
- The screen's real reset effect of 0x886c bit 10 during a microphone run: no panel was shown in that run.
