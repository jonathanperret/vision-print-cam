Sensors-jpeg group: notes (numbers 40-49)

Harness and how to run: build with reference-check/tests/build.sh NAME 0x400, run with run.sh NAME 0x400 plus options.
Flags: each program reads a flag word from 0x3800 (run with --ram 3800:FILE, the file being 4 little-endian bytes).
Bits are in lib/sj-flags.inc. 0 is the page's way. The flag files and the test pictures are in the scratch folder
/tmp/claude-0/s/542776341909/scratchpad (not in the repository). Helpers I wrote (all in tests/lib/):
  sj-i2c.inc, sj-sensor.inc, sj-cache.inc, sj-jpeg.inc, sj-regs.inc, sj-report.inc, sj-flags.inc,
  sj-table.inc (the 349 pairs of sensors.md, generated from that page by a script),
  sj-filters.inc (the 24 scaler words of capture.md and the 40 JPEG words of jpeg.md, generated from the pages).

Host-side steps (not the chip): the JPEG test files and table blobs are made with PIL (scratch: jpegprep.py);
the blob holds the quantizers, counts and symbols that the program turns into the tables. The program makes the
decoder's and encoder's tables itself (first codes, codes by symbol) from the blob.

Gotcha found by me, harness: delay_ms in vpc.inc cannot wait more than about 0.5 s (its 14-bit counter turns over
every half second, timers.md says so, and the loop compares against 16384 ticks). A wait of 525 ms hangs. I wrote
sj_wait_ms in sj-sensor.inc that waits in pieces of 300 ms. The lead may want to fix delay_ms.

Gotcha found by me, emulator: running vpcemu with no arguments does not print the option list. It powers the camera
on from dumps/bootrom.bin and dumps/stock-flash.bin and runs 10 s. I did run it that way once (by mistake, as the
brief said); I did not open dumps/ myself. --help prints the list.

Gotcha: vpcemu --dump ADDR:LEN:FILE takes LEN in hex (16 gave 16 bytes). The emulator's own text for VPCEMU_DUMP
says LEN is decimal. The two disagree.

------------------------------------------------------------------------------
## 40-i2c-register.S: I2C controller, sensor register write and read back

Pages: soc/i2c.md (all of it), clocks-power.md (divider 0x9090 = 143, dividers table), gpio.md (selector 18, bank
registers, "A pin of a peripheral"), camera/board.md (PD13, PD15), camera/sensors.md (steps 1-3 to get a sensor
answering, as 41 does), camera/power.md (steps 1-9 through pm.inc's pm_on and sj_supplies).

What it does: supplies on, pins as i2c.md gives them, sensor index 0 pulses and clock (sj_index0), then page 1
(write fd = 01), write register 18 = 5a, read it back; page 0, read ID 01 (expect 39); read from address 44 (no
device, expect an error).

First run: worked first time after one bug of mine (a helper clobbered r3, fixed in sj-report.inc).
Result with --sensors: PASS (write 00, read 5a, ID 39, address 44 gives 0x1080, i.e. bit 7 of status).
Without --sensors: write gives 0x100 (no answer in time: the status done bit never comes), and so does the read
from 44. The page says that no device means the status bit may never come, so this is what the page predicts.

Bits of the procedure as coded (the page's words in brackets):
  start = 0x90a0 := 0x80; byte = 0x909c := b, command := 0x10 ["set bit 4"], wait status bit 0, command := 0x01
  ["set bit 0"], status bit 7 = not acknowledged; stop = command 0x40 and wait; read = start, address+1, command 0x28
  ["set 28"], wait, read 0x9098, stop.

Gaps and ambiguities (page, what):
  1. i2c.md, "set bit 4 of the command register" / "set bit 0": does the register keep the earlier bits (0x80 start
     still set), or is each command a value written in full? I wrote each command as the whole value (0x10, 0x01).
     The emulator takes either.
  2. i2c.md, the start command: no wait for done is given after 0x80. I did not wait.
  3. i2c.md, the read: the received byte is not acknowledged (bit 0) before the stop, and the page does not say
     whether "no more" (8) needs a further step. I followed the page literally (28, wait, read, stop).
  4. i2c.md says PD15 is an input (0x804c bit 15 = 1) and PD13 an output. A pin of a peripheral is not switched by
     its block (gpio.md says so), and an open-drain data line has to be driven low by the controller. The page does
     not say who changes PD15's direction during a transfer. I left it as an input as the page says.
  5. The I2C block's clock gate is not in the gate table of clocks-power.md, so whether it has a gate is not known.
     I did not close one.
  6. i2c.md gives the start and stop conditions only as commands (80 and 40). It says nothing about the timing of
     the bus lines, the hold time, or the restart. Bit 7 of the status is the only acknowledge answer given.
  7. i2c.md row "0x8348 2:0 = 3 | 0x8348 5:3 = 7 | pins PD13 clock, PD15 data; PD0, PD1": the second controller's
     selector is the field 5:3 (gpio.md selector 17), which the row mixes in with the pins. Not a real error.
  8. The "wait" of i2c.md ("3 ms is ample at 200 kHz") is not a number the code needs; my i2c_wait counts about
     16k polls (about 1 ms at 144 MHz). Fine.

Emulator behaviour (mistake tests; each run is one flag bit on 40):
  - pins not set up (flag 1):                   passed silently (ID read and write both good)
  - control register bit 7 not set (flag 2):    passed silently; the emulator does not gate the bus on 0x9094 bit 7
  - no stop after the write (flag 4):           passed silently
  - no stop between the halves of a read (flag 8): passed silently; the repeated start is not tried, the page
    says the stop was what was seen to work
  - no sensor clock on PD10 (flag 0x10):         passed silently (the ID and the writes are still answered)
  Conclusion: this emulator models the bus at the level of "address answered or not". The controller's pins, its
  enable bit and the stop are not checked. Its answers say nothing about those steps on a camera.
Not tried: --i2c W:R:V (the option that puts a device of your own on the bus). The page's start, stop and ack
semantics are only partly reflected; a second device at another address was not tried.

------------------------------------------------------------------------------
## 41-sensor-id.S: the image sensor's start, ID and table

Pages: camera/sensors.md ("Pins and clock", "Start" steps 1-7, "The register table", "Registers", "Traps"),
camera/power.md ("Turning on" steps 8 and 9), soc/clocks-power.md (selectors, factory words not used).

What it does: sj_supplies (pm_on = power.md steps 1-7, then steps 8 and 9, selector 0 at level 10 and on, 525 ms
wait); I2C pins; sj_index0 (sensors.md step 2 for index 0, step 3: PD10 clock at 16 MHz, I2C at 200 kHz, stop,
20 ms); ID read with no page written first; step 5 (selector 0 at level 0e, 1 ms, clock at 24 MHz); step 6 (the
349 pairs, 10 ms after the first); readback of page 1 register 18 (expect 40) and page 0 register 1d (expect 25).

First run: worked first time (after moving the table loop into sj_table_write so 42 can use it).
Result: PASS. ID 39; 0 of 349 pairs not acknowledged; readbacks 40 and 25. The emulator's sensor log got 351 writes
(the table's 349 plus the two page writes of my readback), which matches.

Table checks I made from the page (scripts in scratch):
  - 349 pairs (sensors.md step 6 says 349): correct.
  - Page-0 timing registers 08 to 29 that the table sets: 17 (1d 24 09 0a 10 11 16 19 1e 29 13 14 25 27 1f 20 1c).
    Register 08 is NOT among them.

Gaps and ambiguities (page, what):
  1. sensors.md, "The table leaves page 1 chosen" (Registers section). WRONG: the table's last pairs are fd 00,
     1c 00, fd 00, so page 0 is chosen at the end. Checked by parsing the table. (The emulator's log agrees: my
     readback needed fd = 01 before reading 18.)
  2. sensors.md step 4: "Read register 1 of page 0 (fd = 0)": no step writes fd = 00 before it, and the page after
     power-up is not stated. I read without writing fd first; the emulator answered. On a camera the page could be
     anything; a write of fd = 00 first costs nothing and would remove the question.
  3. sensors.md step 5 "selector 0 at level 0e" against power.md step 9 and clocks-power.md selector 0 "level (10)"
     ("on this camera"). Two levels for the same supply. I took step 5 as coming after the ID read (as the order says)
     and 10 as the first value. The page does not say why 0e.
  4. sensors.md "Start" step 1 says "supplies and selector 0 on for 525 ms before the first word to a sensor". Good.
     But the page does not say whether the sensor needs its supply to be off first (I switched bit 5 off before
     turning it on, so that the wait is measured from the turn-on).
  5. sensors.md "Traps": "Writing any [08 to 29] stops the pictures, and putting the value back does not start
     them." The table sets 17 of those registers; register 08 is not one of them. See 42 for what the emulator does.
     Not tested: putting the value back.
  6. sensors.md "Pins and clock": the data pins are set as inputs with 0x804c and 0x810c, but not as "in use" in
     0x838c. gpio.md says a peripheral's pin is marked in use. I did mark them (0x838c) as gpio.md says.
  7. Whether the sensor needs its clock on PD10 to answer I2C at all: the page does not say. (Emulator: not needed,
     see below.)
  8. Index 0's power-down sequence "PD1 low, 50 ms, high, 20 ms, low" ends low, which is awake (active high). That is
     consistent, but the page never says in words that low = awake; it is only inferable from "active high".
  9. The sensor ID ("39") is read with no capability for other ID values in this program; the page says other IDs
     exist (3a, 35, 20) and need other tables. Not used.

Emulator behaviour (mistake tests on 41):
  - 100 ms instead of 525 ms (flag 0x40): PASSED. The ID answered at 0.33 s. The emulator's rule ("less than 500 ms
    after selector 0 comes on: no answer") did not fire. The emulator sets selector 0 on at a RAM launch, and in RAM
    launches it does not gate the sensor on 0x8868 bit 5 at all (see next).
  - selector 0 never on (flag 0x20): PASSED. With bit 5 of 0x8868 clear the sensor answers and takes the table.
    The emulator README says the bit is needed "in stock mode" only.
  - no clock on PD10 (flag 0x10): PASSED (ID and table answered).
  Conclusion: the 525 ms rule and the supply's bit are not checked by this emulator in RAM launches.

------------------------------------------------------------------------------
## 42-capture-frame.S: sensor input, three NV21 pictures (320 x 240)

Pages: soc/capture.md ("Start" steps 1-9, the filter words, "Events", "For each picture"), soc/cpu.md ("Caches and
DMA"), camera/sensors.md (41's start), soc/clocks-power.md (gate 27).

What it does: RAM_START; 41's sensor start (supplies, index 0, clock 24 MHz, table); CPU fills the buffer
0x02100000 (luma, 76800 bytes) and 0x02112c00 (VU, 38400) with 0x80; drop (0x1814) the buffer's lines; capture steps
1 to 9 (gate 27 open; 0xb000 = 0x286; 0xb01c = 0x01df027f; 0xb014 = 0x8002f818; scaler registers; the 24 filter
words; 0xb068 = 320; bit 22 of 0xb004; bit 19 of 0xb008 then wait for it to clear, at most 60 ms; 0xb060/0xb064;
0xb00c = 0x5a; 0xb014 |= 0x8008005a; bit 18 of 0xb018; bit 31 of 0xb014 and bit 0 of 0xb000). Three pictures: wait
for bit 1 of 0xb00c, write the value back, drop the 115200 bytes, set 0xb060/0xb064 and bit 18 again. Stop (bit 31
of 0xb014, bit 0 of 0xb000).

First run: worked first time. Result PASS: 3 pictures; the luma of the third matches the scene picture
(640 x 480 PPM I made, a horizontal gradient and a white square), box-averaged to 320 x 240: mean absolute difference
0.26 (the mirrored picture gives 38). The VU pairs carry colour (V 232, U 148 at a red-ish place of the scene).
Frame size as the page says: 320 x 240 luma, 320 x 120 VU pairs (the bytes are as the page's layout says).

Gaps and ambiguities (page, what):
  1. capture.md step 2: "0xb000 = 286". Written without a "0x" like the other values, and 286 decimal is 0x11e,
     which does not have the fields the page names (field 7:6 = 2, byte order 2 at 9:8, polarities at bits 2, 1).
     The fields only add up in hex: 0x286. The page mixes hex and decimal without saying which; jpeg.md writes
     "320 (800 in decimal)" explicitly, which shows that the unmarked numbers are hex. I used 0x286.
  2. capture.md step 4: "0xb184 = (640 << 16) / (w / 2), 0xb188 = (480 << 16) / (h / 2)". With w = 320 (the output
     width) that is 4.0 (0x40000) for a 2:1 scale, which looks off by a factor of two; with the w of the scaler's own
     input it does not fit either. What w is, and why /2, is not said. I used 0x40000 for both.
  3. capture.md step 8: "set 8008005a in 0xb014" after step 3 wrote 0xb014 = 8002f818. "Set" can mean write or OR.
     I used OR (0x800af85a). Not tested the other way.
  4. capture.md step 4 "24 filter words" and jpeg.md "The filter words": not explained (the page says so). Used.
  5. capture.md "Events" table: bits 5, 8, 11, 17, 18, 19 are "errors, ? each": not used.
  6. The page does not say that gate 27 is open at reset or closed. The emulator starts it open; I closed it in
     the flagged test only.
  7. "Buffers are on multiples of 32" (capture.md) versus cpu.md "lines of 16 bytes ... aligned to 16". Used 32.

Emulator behaviour (mistake tests on 42):
  - gate 27 closed (flag 0x100): NO PICTURES, the program reports 0 of 3 and FAIL. Refused (silently by the block,
    which is what the page says a stopped clock does).
  - PD10 not the sensor clock (flag 0x10): NO PICTURES, FAIL. Refused.
  - timing register 1d set to 0 after the table (flag 0x200): NO PICTURES, FAIL. Refused (1d is in the 17).
  - timing register 08 set to 0 after the table (flag 0x400): PICTURES CONTINUE (3 of 3). The page says any of
    08 to 29 stops them; the emulator stops them only for the 17 the table sets. Reference and emulator disagree.
  - no drop of the CPU's buffer lines before the first picture (flag 0x80), run with --cache-contents: PASSED,
    no corruption. See the cache probe (49) for why the emulator does not show the hazard.
  - Cache probe 49-cache-probe.S: the CPU writes AAAAAAAA to 0x02100000, --ram-at puts 11111111 there at 0.2 s,
    the CPU reads it (A1), writes back and drops (0x1814), reads again (A2). Result, with and without
    --cache-contents: A1 = 11111111 and A2 = 11111111, RAM at the end 11111111. The CPU's stored value did not stay
    in the cache (or the RAM write from --ram-at reached the CPU's view). So the emulator does not show a stale line
    or a write-back over a block's data. The page's "drop before and after" rule cannot be checked here.

------------------------------------------------------------------------------
## 43-jpeg-decode.S: JPEG decode of a baseline 4:2:0 file to NV21

Pages: soc/jpeg.md ("Reset, both ways", "Decode" with the table list, the register list, the horizontal ratio
formula, "no end of input"), soc/memory-map.md (tables at 0x66400, 0x66000), soc/cpu.md (caches), soc/interrupts.md
(0x4800 enable bits, for "mask lines 16 and 22").

What it does: reads the blob at 0x02080000 (quantizers, counts, symbols, the scan start, width/height, file length,
0xc04c and 0xc000 words); 64 zero bytes after the file; write back the file (0x180c, 1 KiB); reset; decoder tables
(jpeg_tables_dec: 796 bytes cleared, quantizers, first codes by the page's algorithm, symbols copied); drop the
output's lines; the register list in the page's order; 0xc000 = 0x20000063 (go); wait for bit 6 of 0xc040; error
bits 0x3120; stop; zero the registers; drop the output again.

First run: the block reported done at once, with 0xc040 = 0x40 (no error). The output did not match PIL.

What I checked (all of this is the chip's table layout as the page gives it):
  - the tables in memory, read back with --dump: quantizers, first codes and "symbols before" for all four tables
    agree with the hand computation (e.g. DC 0: codes 0,0,2,14,30,62; symbols before 0,0,1,6,7,8). Correct.
  - the Y/chroma word for 0xc04c: 0x349d2412 for 4:2:0 (my formula from the page's rules gives this; 4:4:4 would be
    0x349d2409).
  - the scan start: 623 (0x26f) rounded down to 0x26c, 24 bits skipped; using the unrounded start with 0 bits gives
    the same output.

Results against PIL (the same JPEG decoded by PIL, which is the reference here):
  - PIL-made 64 x 48 file (in75.jpg): mean absolute error in Y about 68 (max 221). Wrong.
  - the block's own encoder output (see 44, which PIL decodes correctly at mean error 4.5 vs the source): decoded
    by 43, the Y error is also about 68. The first 8x8 block is roughly right (8 8 9 11 vs 7 7 9 10); later ones
    are not. Output blocks 0, 1, 2 match picture blocks (r0 c1), (r0 c3), (r0 c5) at error 5-8, i.e. one block off.
  - a flat 64 x 48 grey picture: the first 3 blocks (192 bytes) are 128 as they should be; everything after is
    not written or wrong.
  - a 16 x 16 gradient: only the first 64 bytes are the decoder's (rows of 8 values, 8x8 block contiguous). Bytes
    64 to 255 are the same in every run, so the decoder did not write them.
  - 0xc0c0's stride (bytes from line to line) is ignored by the emulator: the output is 8 x 8 blocks in memory
    whatever stride I give (8, 16 or 128 tried).
  - the 4:4:4 test (0xc04c = 0x349d2409, bit 16 of 0xc000 set) gave the same bytes as 4:2:0. The sampling words
    are ignored by the emulator's decoder.
  - natural order instead of file (zigzag) order for the quantizers: row 0 changed, still wrong.

Gaps and ambiguities (page, what):
  1. jpeg.md "Decode", the output: the page says "bytes from line to line of the result" (0xc0c0) and gives the
     Y and VU plane addresses, but not how the blocks are arranged in memory (raster lines, or MCU/8x8 order). Only
     raster lines are implied. The emulator's arrangement is 8x8 blocks contiguous.
  2. jpeg.md "Decode": the quantizers are stored "in the file's order" (zigzag). The page does not say whether the
     block expects zigzag (natural order is then fixed by the block) or natural order. My test with natural order
     changed the output but did not fix it, so I cannot say which.
  3. jpeg.md "Reset": "mask lines 16 and 22" names no register; interrupts.md gives 0x4800 as the enable word
     (set to enable). Read it as clearing bits 16 and 22 of 0x4800.
  4. jpeg.md "Decode": 0xc04c's horizontal sampling "2 for the first component ... others not tried": the 4:4:4
     value is untested on the chip, and the emulator ignores it.
  5. jpeg.md: "the program parses the header itself". The page does not list which header values the program needs
     beyond the tables (the scan's first byte, the width and height, the file's length). I took them from the
     host's parse and put them in the blob: a host step, not the chip.
  6. jpeg.md "Decode": 0xc024, 0xc028 "0: no length is given"; the length of the file is in no register, so "no end
     of input" plus 64 zero bytes is the only protection. Done as the page says.
  7. The output's 32-byte alignment (memory-map.md: compositor, JPEG, 32 bytes, "less was not tried") is used.
  8. jpeg.md table memory: "0x66400 ... +796 bytes": the decoder's table block and the encoder's
     (0x66000..0x66cff) do not overlap as used. Fine.

Emulator behaviour (flagged variants):
  - gate 31 closed (flag 1): no done in 2 s, FAIL. Refused (silent).
  - tables not made (flag 2): no done within the wait (not run to the end; 1 s run showed no status). Not judged.

------------------------------------------------------------------------------
## 44-jpeg-encode.S: JPEG encode of a 64 x 48 NV21 picture to a file

Pages: soc/jpeg.md ("Encode", the encoder's tables at 0x66000 and the code tables, the register list, "stop it as
after a decode", the end-of-file rule), memory-map.md.

What it does: RAM_START; write back the picture (4608 bytes), drop the output's lines; reset; encoder tables
(jpeg_tables_enc from blob_enc: quality-50 quantizers from PIL and annex K Huffman tables from PIL's standard
output); the register list in the page's order (0xc000 = 0x0440ec01, bit 8 go-set, 0xc0a4 = 8 then 0x320,
0xc014 = 0x32310000 literal with bits 29:28); wait for bit 6 of 0xc040; print 0xc01c and the first two bytes.

First run: worked first time. The block reported done at once; 0xc01c = 0x02300360 (864 bytes); the file starts
FF D8 FF E0 (JFIF). The byte FF D9 is at 862, i.e. the last two bytes of the 864 (the page's search rounds the end
to 8 and looks back; it is found).
Validation by PIL (on the host, not the chip): the 864 bytes decode as a 64 x 48, 4:2:0, three-component JPEG.
Mean absolute RGB error against the source picture 4.5 (PIL's own quality-50 encode of the same picture: 4.41);
the block's output differs from PIL's quality-50 encode by 0.88 on average. So the encoder output is a valid JPEG
and the encode path works in this emulator.

Gaps and ambiguities (page, what):
  1. jpeg.md "Encode", "set 8 to 0xc0a4, then 320 (800 in decimal) to 0xc0a4": what 0xc0a4 is, is not said. The
     emulator needs these writes: without them there is no done (the flag test below). Unexplained; used.
  2. jpeg.md "Encode": 0xc030 = 03000258 is in the register list and has no meaning given. Used as written.
  3. jpeg.md "Encode": 0xc014 "its end (room in bytes ... added to the start), with bits 29:28 set": whether the bits
     are ORed into the address, and what they do, is not said. I wrote start + room with 0x30000000 ORed. The
     emulator does not care (the no-bits variant gave the same file, see below).
  4. jpeg.md "Encode": "wait for bit 6 of 0xc040; an error is any of 89 with bit 6 clear, or any of 3120". The phrase
     "any of 89 with bit 6 clear" is not clear (a mask 0x89 with bit 6 as a condition, or something else). I coded
     it as: error if 0x3120 bits are set, or 0x89 bits are set with bit 6 clear.
  5. jpeg.md "Encode": the output's start and end: the file's end is 0xc01c, "rounded up to 8; look back up to 7 bytes
     for ff d9". The page does not say what 0xc01c holds when done (the emulator gives an absolute address).
  6. jpeg.md "Encode": "the quantizers are the block's to use and the program's to choose": the page gives no
     quality scale; I used the PIL quality-50 values, so the file's quality is whatever those are.
  7. The Huffman tables must be those the block writes into the header: the header is written by the block itself
     (it wrote DQT 0x43 bytes and the tables). Consistent with the page.
  8. Output buffer alignment: the output was at 0x02300000 (32-aligned). Not tested unaligned.

Emulator behaviour (flagged variants on 44):
  - gate 31 closed (flag 1): no done in 2 s (0xc01c = 0), FAIL. Refused, silently.
  - the 0xc0a4 writes left out (flag 2): no done (0xc01c = 0), FAIL. Refused. So the emulator requires them.
  - 0xc014 without bits 29:28 (flag 4): done, same file size (864). Passed silently.

------------------------------------------------------------------------------
## 49-cache-probe.S: probe of the data cache against a block's write (not one of the devices, used for 42)

See 42 above. Result: the emulator returned the RAM value after a RAM write made behind the CPU's back, both with and
without --cache-contents. The emulator does not reproduce the stale-line hazard that cpu.md describes ("No block sees
the caches"; the CPU must drop lines). So the emulator cannot tell a program that drops from one that does not.

------------------------------------------------------------------------------
## Summary of top gaps (for the lead)

1. jpeg.md, Decode: the layout of the decoded output is not given (raster lines with the stride of 0xc0c0, or 8x8
   blocks), and the quantizer order is "the file's" (zigzag) without saying what the block expects.
2. jpeg.md, Encode: 0xc0a4 (8, then 0x320), 0xc030 (03000258) and 0xc014's bits 29:28 are written without any
   meaning; the first two are needed by the block (no done without them).
3. capture.md, step 2 and step 4: "286" is hex but not marked; the scaler ratio formula "(640 << 16) / (w / 2)"
   does not say what w is and gives a 2:1 scale as 4.0.
4. sensors.md, Registers: "The table leaves page 1 chosen" is wrong; the table ends on page 0. Also "Writing any
   [08-29] stops the pictures": the emulator's model stops them only for the 17 registers the table sets, and 08 is
   not one of them.
5. i2c.md: the command register semantics ("set bit 4", "set bit 0") and PD15 as an input during transfers are not
   defined; the start has no done-wait. sensors.md step 5 (level 0e) against power.md step 9 (level 10).

## Top emulator problems

1. The JPEG decoder's output does not match a valid JPEG (PIL decodes the same file; the emulator's encoder output
   decodes fine in PIL): output is 8x8 blocks contiguous, the stride of 0xc0c0 and the 4:4:4 sampling words are
   ignored, and the picture is wrong from the second block on. (Not known whether the emulator or the reference's
   description is at fault; the encoder's output shows the tables are right.)
2. The I2C controller and the sensor's supply are not checked: pins, the enable bit, stops, the clock of the sensor,
   selector 0's bit 5 and the 525 ms rule all pass silently in RAM launches.
3. The cache is not modelled as the page describes: a dirty line over a RAM write is not seen, and dropping lines
   does not write back what the CPU changed (probe 49, and the no-drop test of 42 passed silently).
4. The sensor's timing register 08 does not stop pictures (the page says any of 08 to 29 does).
5. --dump takes LEN in hex; the emulator's note says decimal for the environment variable. And running vpcemu with no
   arguments boots and runs the stock camera rather than printing the option list.

## Not tried, and why

- --i2c W:R:V (a device of my own on the bus): the flags of 40 cover what the page's steps are for; no time.
- The unaligned output buffer for JPEG; the second JPEG block (0xb800), the second I2C, the raw capture path (0xb040),
  the other sensor IDs (3a, 35, 20), progressive or other-size JPEG: outside the page's first-tier claims or not
  in the list.
- Writing a register back after 08 to 29 has been stopped (the "putting the value back does not start them" trap).
- The decoder with a 4:2:2 file and with a restart interval: the page's claims about them are untested.
- Decoding PIL's file with the decoder's tables built by the program from a file's DHT of the encoder's: done in
  the sense above (the block's own file), not separately.
- The real camera: none here; nothing was written to flash or to a card.
