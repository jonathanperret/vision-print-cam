# power-usb-printer: notes (programs 50 to 59)

Read only: docs/hardware/ (README, camera/power.md, camera/printer.md, camera/board.md, soc/clocks-power.md,
soc/gpio.md, soc/usb.md, soc/adc.md, soc/boot.md, soc/timers.md, soc/registers.md, soc/i2c.md),
emu/README.md, reference-check/tests/ (build.sh, run.sh, lib/vpc.inc, lib/pm.inc, lib/ram.inc, lib/panel.inc, 01-04).

Mistake I made: I ran `vpcemu` with no arguments once, to see its options. That started a full stock
power-on, which loaded the BootROM and flash from dumps/ (the emulator's own default; I did not open the files).
Use `--help` for the option list. Nothing else from dumps/ or the excluded folders was read.

Helpers written (new files, the lead's files untouched):
- lib/pup-util.inc: PUTS, PUTHEX, WAIT_US, DELAY_S (100 ms steps)
- lib/pup-clock.inc: pup_read32 (command, four bytes in), pup_write32 (command, value) for the power chip
- lib/pup-head.inc (macros HEAD_START, HEAD_STOP, PHASE) and lib/pup-head-routines.inc (motor_set, motor_next,
  head_strobe, head_line, adc_read_ch1)

## Programs

| No | Name | Result in the emulator |
|---|---|---|
| 50 | 50-clock-alarm.S | PASS: clock set and read; alarm 5 s ahead fires with bit 1 of 0x88e0 at clock 0x10000006 |
| 51 | 51-alarm-not-armed.S | mistake: no alarm within 10 s (as the page predicts; the program prints FAIL, which here means the expected result) |
| 52 | 52-bus-gate-closed.S | mistake: bit 17 of 0x8840 set. Emulator logs "the bus ... is used with its clock stopped ... it does nothing" once; the program reads 00000000 and writes do nothing, with no error |
| 53 | 53-lamp-led-off.S | lamp PB0 read back 1; PA7 blinked 5 times; power-off: "PM 0x40 = 02: main power domain released", run ends |
| 54 | 54-watchdog-no-off.S | mistake: watchdog started (selector 5) and never stopped; "watchdog expired ... the camera would restart here" at 1.82 s |
| 55 | 55-usb-device.S | PARTIAL: reset seen, device descriptor sent, SET_ADDRESS accepted (address applied at the next event), device descriptor requested again and sent. Configuration reply sent but the host logs "configuration of 0 bytes, 0 interfaces" (unresolved, see below). String request refused |
| 56 | 56-printer-line.S | PASS: thermistor 700 read, job steps 1 to 9, one line of 64 passes (2 x 32) in the emulator's head log, paper strip written. No feed |
| 57 | 57-printer-guard.S | mistake: PB6 on while PA9 high. "REFUSED: PB6 (print head supply) switched on while PA9 (strobe) is high" at the write; run stops |
| 58 | 58-printer-strobe-long.S | mistake: PA9 high for 3 ms. "REFUSED: PA9 ... high for more than 1 ms" at about 1.7 ms of strobe; run stops |
| 59 | 59-usb-gate-closed.S | mistake: USB clock gate (0x8844 bit 0) left set. Emulator logs "the USB controller is used with its clock stopped ... it does nothing" once; the host never sees the device |

Not run: the `--alarm-wake` start (documented for the no-program case only, which runs the stock firmware from
dumps/), `--uart-pin` view of the UART text (noticed, not run).

## 1. Clock and alarm (camera/power.md "The clock", "Alarm", "The bus")

Pages used: power.md (The bus, The clock, Alarm, Turning on), registers.md (0x88e0, 0x88e4, 0x88ec), lib/pm.inc (pm_on, pm_read, pm_write).

- Worked first time for the clock: read e0 gave 0x32bfc5c0 (the emulator's start clock); f0 with 0x10000000 then e0
  after 2 s gave 0x10000001 (the count is in whole seconds, so the difference is 1 or 2).
- Alarm: 51 with a time, 58 |= 0x21, 0x88e4 = 7 to clear; bit 1 of 0x88e0 came up 4.1 s later at clock 0x10000006.
  Worked first time once the helper's delay was fixed (see harness finding).
- The alarm read (command 50) returned 0 both times, although the alarm then fired. The emulator's bus log does
  not show the read. Unknown whether the emulator models command 50, or the page's read command is wrong.
- Mistake 51: no pending bit for 10 s, as expected. Mistake 52: silent zeros with one emulator log line.
- Gaps/ambiguities:
  - power.md "The bus", step 1: "Set 140 in 0x88e0" reads as a value write (which would also set bit 6); the
    working code ORs bit 8 only. Say which.
  - registers.md, 0x88e4: "1 written clears bit 0, 1 or 2": the value 7 clears all three; the wording mixes
    bit and value (power.md says "0x88e4 = 7", clearer).
  - The page does not say what the alarm read returns, nor whether the alarm bit survives a restart (it says
    "open question"; fine, but the read command has no check value anywhere).
  - The clock's sub-second phase relative to a write is not given; a program cannot tell the write's
    moment from the count.

## 2. Lamp, status LED, turning off (power.md "Lamp and status LED", "Turning off"; board.md)

- Lamp PB0 (bank B, bit 0): PIN_OUT 1,0,1 lit; read back 1 (camera/board.md and gpio.md agree).
- Blue LED PA7: taken from the UART with selector 2 = 0 (uart.md, gpio.md). Blinked fine.
- Turning off, as the page lists it: backlight (54 bit 6) off, 54 bit 5 clear, 44 = 10, 42 = e0, 40 = 02.
  The emulator ends the run at 40 = 02 ("main power domain released").
- Gaps/misleading:
  - **power.md "Lamp and status LED", blue LED: "text sent on it makes it flicker"** states as measured what
    uart.md (same subject) says is unseen: "Nobody has read this output on a camera: no pad for it is known."
    The two pages contradict each other. The emulator prints a warning for UART text on PA7 with the UART pin
    selected in the wrong state; with PA7 taken back the text is shown only as "on no pin".
  - "Turning off" does not list the lamp (PB0) or the head supply's pin writes ("head supply off": PB6 low is
    not written as a pin step). I turned the lamp off first; the page should say whether that is needed.
  - "Wait until POWER is let go": no way given to read the POWER key (it is on ADC channel 3, keys.md) in the
    turning-off text. Not tried.
  - The stop of the watchdog is in the list but its interaction with feeding is not (see 54 and the printer).
- Mistake 54: the watchdog is the only thing that keeps the camera running after a skipped 40 = 02; it restarts
  the chip at 1.82 s, as clocks-power.md says.

## 3. USB as a device (soc/usb.md)

Pages used: usb.md (Registers, Packets, Start, Endpoint 0, Traps), clocks-power.md (gates), gpio.md.
General knowledge used for: the USB setup packet layout, the device and configuration descriptors (test IDs
1234:5678, one interface, class ff), and the standard requests (SET_ADDRESS 5, GET_DESCRIPTOR 6,
SET_CONFIGURATION 9, refusing others by stall).

How far it got from the reference alone:
- Start (steps 1 to 14) ran with no error; the emulator's controller model accepted the register writes.
- Bus reset seen by polling INTRUSB bit 2; INTRTX bit 0 seen for endpoint 0.
- The request packet: RXCOUNT must be 8 before the packet is a setup request. Status packets (0 bytes) would
  otherwise be decoded as requests (I did not see one in the emulator, so the check is untested).
- GET_DESCRIPTOR device (18 bytes), SET_ADDRESS (written to FADDR at the next endpoint 0 event), GET_DESCRIPTOR
  device again, and GET_DESCRIPTOR configuration were all sent. The host's string request was refused.
- Unresolved: the emulator host logs "configuration of 0 bytes, 0 interfaces" after the configuration reply. A
  9-byte reply with wTotalLength 9 gave the same line. The host's log does not show what it received, and all the
  exchanges happen at the same emulated instant (0.0855 s), so I could not tell whether my reply is wrong or the
  host's count is. Not resolved.

First-run breaks, and what they teach about the page:
1. **Packet byte order (usb.md, Packets).** The page says the packet memory "the CPU reads and writes in words".
   A word read at 0x8000 gave 0x01000680 for the bytes 80 06 00 01 (the first byte in the low bits of the word).
   Byte reads (l.lbz at 0x8000+i) gave the bytes in order. The page does not say which is right on the camera,
   nor whether byte access to the packet memory is allowed. This is a real gap for anyone writing a request
   decoder; the emulator is "invented" for the controller, so it does not settle it.
2. **CSR0 bit numbers and values.** The table lists bit numbers ("0 packet there", "1 packet to send") while the
   text and the examples use values ("write CSR0 = 02", "0a", "48", "80"). Both are correct readings of the same
   bits, but the mixed convention cost a debugging pass. Say "bit n" throughout, or give values only.
3. **RXCOUNT** is given in Endpoint 0 ("RXCOUNT is 8") but not that a status packet has RXCOUNT 0; the only sign
   is the count.

Gaps and ambiguities:
- usb.md, Start step 11: "clear bit 0 of 0xd840; 0xd804 = 1f; until bit 3 of 0xd804 is set" belongs to the
  second controller (usb.md, "The other controller"), whose use on this camera is "not known". The sequence
  here includes it without saying whether this camera's connector is on it. I did the step with a 1 s timeout.
- Start step 1, "clear bit 1 of 0x0018 if the handler is not ready": not clear what decides "ready".
- Sending on endpoint n: "0x9844 = length | 1 << (13 + n)" while "bit 19 + n says which buffer": does the write
  toggle the buffer bit or keep it? Not tried (endpoints 1 to 4 not used).
- Speed and descriptors are not the page's business, but the page does not say what the BootROM's loader
  (vendor 1908:3319, board.md) presents, so a program cannot copy it.

## 4. Printer (camera/printer.md; board.md "What must not be done")

Pages used: printer.md (Pins, A job, A line, Heat, Times, Traps), board.md, adc.md (One reading), i2c.md,
gpio.md, uart.md, clocks-power.md (gates, watchdog).

- 56-printer-line: the job's steps 1 to 9 were carried out with the page's order; one motor half-step
  (phases from the eight-entry table), one line of 384 dots in 2 half-lines x 32 passes, dot 383 first, latch,
  strobe per pass (base 84 units + 1 per 8 heated dots), watchdog fed after each half-line, step 9 at the end.
  Emulator head log: 64 strobes, 63 latches, motor events; the strip is written (1 dot row at 0.1 mm).
  Thermistor 700 (--adc1 700) gives no refusal; 350 (too hot) and PA7 = 1 (no paper) stop at the right place.
- Mistakes: 57 (PB6 on with PA9 high) and 58 (PA9 high 3 ms) both refused by the emulator, with the message above.

Gaps and ambiguities:
1. **Pulse timing (printer.md "Heat": "in units of 1.667 us")**: no method given to make a 1.667 us unit.
   I used a WAIT_TURNS loop (ram.md: "about 8 cycles a turn") at 30 turns a unit. The emulator measured the
   first strobe at 105.125 us where 140 us was intended, which is about 6 cycles a turn under the emulator's
   cycle model. Either the 8 in ram.md is wrong, or the emulator is; on the camera it is unknown. Give a timer
   method (timers.md has a CPU-cycle counter: control 0009, period ffff) for the pulse.
2. **Watchdog**: the page says "after each half-line feed the watchdog" but a feed with 50005 also starts a
   stopped watchdog (clocks-power.md, "50000 + n starts it, or feeds it"). The job's end does not stop it, so
   a program that stops after step 9 is reset 1.8 s later. I added 5500 at the end (my assumption).
3. **Step 9 "then PD13, PD15, PA6, PA7 and the I2C back as they were"**: "as they were" is not defined; I did not
   save or restore them.
4. **Steps 6 and 8**: the feed (step 8) and the motor's "phases all 0" are given, but whether the phases should
   also be 0 at step 9 when the feed is not done is not said. I wrote 0 at the end.
5. **B/W "in one go"**: the page says the same 32 passes with "at most 128", but does not say whether the half
   lines still alternate, or whether there are four motor half-steps a line in B/W. Not tried.
6. **Pulse limit**: board.md says "keep pulses short, with a limit that no fault can pass"; printer.md gives
   120 units (200 us) as the routine's limit. The emulator refuses at 1 ms; this is the emulator's own limit
   (its manual says "the limits are ours, not the hardware's"). Not a conflict, but a reader cannot tell the
   page's limit from the emulator's.
7. **Thermistor reading**: adc.md is clear once read, but printer.md step 5 does not say which ADC call to make;
   I used adc.md "One reading" with a 20000-turn bound on the busy wait (my assumption).

## 5. Harness and emulator findings

- lib/vpc.inc `delay_ms`: the 14-bit counter wraps every 16384 ticks (about 500 ms); a call with 2000 ms never
  returns (it waits for 65536 ticks). The comment says "wraps every 16384" but not that the delay must be below
  that. I used 100 ms steps (DELAY_S in lib/pup-util.inc). Worth a note in the header.
- Emulator: running `vpcemu` with no arguments starts a full stock power-on (with dumps/), 50 KB of log, about
  10 s. Not a fault, but easy to do by accident; `--help` is the safe option list.
- Emulator: the alarm read (command 50) returns 0; the bus log shows no reads of the clock or alarm.
- Emulator: writes to the power chip's clock and alarm, and the alarm bit, behave as the page says.
- Emulator: the closed-gate cases (52, 59) log once and carry on; the program sees zeros and no error.

## Not tried, and why

- B/W printing and the feed (steps 8 and the motor's 2.1 ms feed steps): not needed for one line.
- The second controller of USB (0xd800 block), sending on endpoints 1 to 4, isochronous audio/video: not in the
  list; the USB host would need them.
- Reading the POWER key, the battery level (power.md "Battery"), the charge bit (21 of 0x88e0): not in the list.
- The alarm after a restart (the alarm-wake start): needs the stock firmware path; not run.
- Printer restore of PD13/PD15/PA6/PA7/I2C after the job: not known what "as they were" means (see gaps).
