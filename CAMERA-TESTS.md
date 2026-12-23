# Tests to run on the camera

What only the real camera can answer. **Ask the owner before each session.** Everything here is RAM only: no flash write (V2 and V3 carry a risk of one, see there). Tick a test off by
moving its result, with date, build and log name, to the file it belongs to (AGENTS.md or the notes named).

## Interrupts (background: `re/interrupts.md`)

An SPR read outside the implemented set does not raise an exception on this chip: the CPU stalls and the watchdog resets it (SDK
`research/spi-boot-recovery.md`, sister camera). So read the risky ones last, one at a time, logging before each read.

| # | Test | How | What it settles |
|---|---|---|---|
| I1 | Read `0x4804`, `0x4800`, `0x480c`, `0x18` | read-only, needs no image of its own: start any image of ours (`tools/ramlaunch.py ...`), then `.venv/bin/python tools/apxd.py irq` and note the four lines. The SDK never writes `0x4804`; it does switch lines off in `0x4800` | which lines go to `0x50` by default; what "none pending" reads as. If bit 7 is set the value was inherited from the stock firmware, which sets it |
| I2 | Read `0x11` and `0x18` before and after a compare | read-only | whether `0x18` is the status register, an alias, or a separate enable register |
| I4 | One timer interrupt through vector `0x50` | small image: known values in all registers and the flags, own stub that dumps everything to memory, one shot, then masked. Printer untouched, PA9 driven low first | what the hardware saves, state of the enable bits on entry, whether `l.rfe` restores them and the flags |
| I5 | The same through vector `0x80` | as I4, line routed by `0x4804` | whether the CPU switches register sets there (the stock stub saves only r9, EPCR, ESR), and whether r1 switches too |
| I6 | Read the shadow registers (`0x400` up) and the configuration registers | **may stall and reset**; last | whether an RTOS can reach the other register set |
| I7 | Two lines pending at once; an interrupt re-enabled inside a handler | after I4 and I5 | priority, nesting |
| I8 | Latency and longest masked time, with DMA to the screen running | tick counter in the stub | whether sound, keys and capture can move to interrupts |

**One image does all of them: [irqtests/](irqtests/README.md)** (emulator only so far). SPR `0x11` is read with I6, last: no read of it was found in the stock firmware. Steps, about 2 minutes:

1. Camera on with the card, plugged in, the card unmounted (`diskutil unmountDisk`), the broker running.
   `.venv/bin/python tools/ramlaunch.py irqtests/build/irqtests.manifest.json`, then at once
   `.venv/bin/python tools/apxd.py follow | tee logs/irqtests-<time>.log`, left running to the end.
2. Wait for FIRST PART DONE on the screen (about 15 s).
3. Press SHUTTER once. Either values appear to the end of the list, or the screen freezes on READING and the camera restarts: the last line of
   the log then names the register. To go on, launch again, DOWN past it, SHUTTER.
4. POWER held until the screen goes dark, then let go: off.

After I1: correct the routing in `emu-rs/core/src/stock.rs`. After I4 and I5: replace its invented register copy by what was seen.
Do not enable interrupts while the print head supply (PB6) is on: anything that delays the end of a strobe lengthens the heating.

## USB entry (background: `re/usb-entry.md`)

| # | Test | How | What it settles |
|---|---|---|---|
| U1 | `0xDA` with no card, sent to the undeclared endpoint 1 in webcam mode | from the owner's Mac with `tools/macos-cardless/` (its README has the steps, the security settings and how to undo them): `enter.py` first, which only sends INQUIRY, then `enter.py --loader`; expect `1908:3319` about 1.3 s later. Or a microcontroller with a USB host port, or a Linux kernel module | whether the loader can be reached without a card |
| U3 | A class request with wIndex `0x0500` in webcam mode (`21 01 00 00 00 05 00 00`) | from any computer; expect the camera to restart or hang until its watchdog (7 s) | that the emulator's crash is real; nothing more is expected of it |
| U2 | `0xCD` with a card | only once a harmless address has been chosen and checked in `re/mine.dis`; a wrong address runs arbitrary firmware code, printer routines included | whether a program can be started without the loader |

## Stock video player (background: `re/video-parser.md`)

No image of ours runs here: the stock firmware plays test files from the card. Make them with `python3 re/video/mkavi.py OUTDIR` and copy one
at a time to `VIDEO/MOV00001.AVI`. **Use a spare small FAT32 card, not the owner's**: a crash could damage its contents. Check that `dumps/stock-flash.bin` is at
hand, and take the paper out.

| # | Test | How | What it settles |
|---|---|---|---|
| V1 | `ok`, then `neg` | Play Back page, SHUTTER to play. `ok` should play (a red block moving on blue); `neg` should freeze or restart the camera when the page opens. Neither overwrites memory. Power off and take the card out to recover | that the camera takes our files, and that its parser behaves as in the emulator |
| V2 | `stack` | only after V1, and **with the owner's explicit go-ahead for this test**: open the Play Back page, expect a freeze or restart; power off at once if anything else happens | that the overflow reaches the stack on the camera. **Risk**: after the overflow the firmware runs with damaged memory, and it contains flash-write and printer routines. The emulator stopped at a fault first; the camera may not. Dump the flash afterwards (`tools/camdump.py`) and compare: the settings sector `0x1f8000` may differ, the rest should not |
| V3 | the exploit AVI (`re/video/mkexploit.py`, `re/video-exploit.md`) | **only after V2, and with the owner's explicit go-ahead; higher risk than V2.** Not worth trying until V2 has shown the overflow reaches the stack *and* the real stack addresses are measured: the exploit's three constants (`SHELLCODE_ADDR`, `RETURN_SLOT`, the frame buffer) are the emulator's layout and `RETURN_SLOT` in particular will differ on the camera, so the stock file runs the smash with a wrong target. Re-derive the constants from the device first (an image of ours can read the player's live stack), rebuild, then open the Play Back page | whether finding 1 is exploitable on hardware, not only in the model: that our code runs from RAM and draws to the LCD. **Risk**: same as V2 but worse — on success the camera is running attacker code with interrupts off; on failure it runs with damaged memory near the flash-write and printer routines. Power off at the first unexpected behaviour; dump and compare the flash afterwards |

## Several keys at once (background: `re/keys/README.md`)

| # | Test | What it settles |
|---|---|---|
| K1 | `rust-sdk/keymeasure/`, build `15427d4da3981e4b` (steps below); **ran on the camera 2026-12-23, result below the steps** | whether each key has its own resistor, so that a program can read two keys at once, and the real values and noise |

Steps for K1 (RAM only; it uses the screen, the keys and the USB link, not the printer, sensors, card or flash). About 2 minutes:

1. Camera on with the card, plugged in, the card unmounted (`diskutil unmountDisk`), the broker running.
   `.venv/bin/python tools/ramlaunch.py rust-sdk/keymeasure/build/keymeasure.manifest.json`.
2. Do what the screen asks, 25 times: let go of every key, then hold the keys it names until it says to let go. Press firmly. A step asked for a second time
   means the reading moved. The three-key steps come last. **Never press POWER along with other keys**; it is not asked for.
3. At the end, read the big line at the top: OWN RESISTORS, CHAIN or NEITHER MODEL. A photo of the screen is useful.
4. Hold DOWN, then add BACK, then PRINT instead of BACK: does the yellow line at the bottom name the keys held?
5. Press SHUTTER once (it writes the table to the log again), then `.venv/bin/python tools/apxd.py logs`, and keep it in `logs/`.
6. POWER held 3 s, then let go: off.

**K1 result** (2026-12-23, launched at 11:06): **OWN RESISTORS**, mean error 0.8 counts against 66.6 for a chain, widest reading 7 counts. All 25 steps
done by the owner, no step needed a second try in the part of the log kept (its first lines were lost). Values in `re/keys/README.md`, now also in
`MEASURED` in `rust-sdk/apx/src/ladder.rs`. The owner noticed that the last page does not name UP: it is not among the keys that page asks the decoder for. POWER
was not part of the test; the owner saw it read 6 whatever else was pressed.

## Rust device bindings

| # | Test | What it settles |
|---|---|---|
| R1 | `rust-sdk/devices/`, build `f46c853cb2aa6f7b` (steps below); **ran on the camera 2026-12-23, result below the steps** | the safe Rust layer on real hardware: flash read by an image of ours, card used while the sensors run, photo saved, photo and text printed |

Steps for R1 (RAM only; the flash is only read; **SHUTTER adds files to the card**, in `/PHOTOS`, so use the 2 GB card whose contents are
backed up; paper in the camera, battery charged):

1. Camera on with the card, plugged in, the broker running. `.venv/bin/python tools/ramlaunch.py rust-sdk/devices/build/devices.manifest.json`.
   After a second or two the front lens's live picture shows, with a line of help at the bottom. Is it upright, in natural colours, free of tearing?
2. `.venv/bin/python tools/apxd.py logs`: expect `printer Ok("ready")` and `flash 5e4015 ... crc 7a82267d` (the CRC of `dumps/stock-flash.bin`;
   another value means the flash was read wrongly, or has changed since the dump).
3. BACK: the screen lists the flash and the card's files. BACK again: the live picture returns.
4. SHUTTER: "SAVING...", then `/PHOTOS/IMG0001.BMP`. Then M (the other lens) and SHUTTER again.
5. DOWN: the paper moves 80 lines, nothing is heated. If it does not, stop here.
6. UP: a framed text page with sixteen greys. Is the text readable, not mirrored? At any smell or smoke: POWER held 3 s once the job ends, unplug, and do not go on.
7. PRINT: a photo, as printer5 prints them.
8. `tools/apxd.py logs` again and keep it in `logs/` (it has the saving time and each job's pulses and temperatures).
9. POWER held 3 s: off. Then look at the two BMP files on a computer, and that the card's other files are intact.

**R1 result** (2026-12-23, launched at 10:35, logs `logs/devices-r1-20261223-*.log`, not in Git). Owner, asked about each of steps 1 and 3 to 7:
"all steps done, everything worked". From the image's log:

- `printer Ok("ready")`; the driver refused to print over the live picture (`CameraRunning`), as in the emulator.
- Photos saved to the card while the camera is in use: `IMG0001.BMP` in 1775 ms, `IMG0002.BMP` (other lens) in 1341 ms.
- Photo print: 512 lines, 32768 pulses, longest 120 units, supply on 12.97 s, thermistor 846 at the start, 742 lowest.
- Text page: 220 lines, 14080 pulses, longest 119, supply on 5.42 s, thermistor 780, lowest 767. Feed alone: 80 lines, no pulse, 1.07 s.
- One DOWN was refused, `Resting { ms: 974 }`: that is `REST_MS` (5 s) in `rust-sdk/apx/src/printer.rs`, a rule of ours; per the owner the stock
  firmware does not wait between prints. Removed the same day (build `13632965db83fa78`; launched on the camera
  at 10:51, owner: the printer test, pages one right after the other, worked fine; the log kept only two feeds, both normal).
- **Flash CRC `9f7ae883`, not the `7a82267d` of the dump: the flash had changed, and the image read it right.** A new read-only dump the same day
  (`tools/camdump.py`, 10:43, two identical passes, kept out of Git) has that very CRC. It differs from `dumps/stock-flash.bin` in two bytes, both
  in the stock firmware's settings sector: `0x1f8090` `16` -> `15` and `0x1f81fc` `ec` -> `eb`. The second looks like the sector's checksum (it moved by
  the same amount; inferred). Which setting the first is, is not known. The expected CRC in step 2 therefore holds only for unchanged settings.
- POWER held 3 s: the camera goes off when the key is released (owner), as coded (`wait_for_power_release` in the SDK's `power.c`).
- The two BMP files open on the Mac: 640x480, upright, natural colours, one from each lens. Compared by name, size and date, the card's other files
  are unchanged except `VIDEO.LST` (same size, new date; probably the stock firmware at start-up) and macOS's own index files.

## Sunday Drive

| # | Test | What it settles |
|---|---|---|
| D1 | `rust-sdk/drive/`, build `c6d7b69e2aedf5b9` (steps below) | the real frame rate, how it handles with the real keys, sound and printing in one image |

Steps for D1 (RAM only; it uses the screen, keys, speaker and, only in step 7, the printer; no sensors, card or flash):

1. Camera on with the card, plugged in, the card unmounted (`diskutil unmountDisk`), the broker running.
   `.venv/bin/python tools/ramlaunch.py rust-sdk/drive/build/drive.manifest.json`. Or copy `rust-sdk/drive/build/DRIVE.APX` to `/APPS` on the
   card and start it from the `sdboot/` launcher.
2. The title shows the car driving by itself. Any key, then SHUTTER on DRIVE. DOWN: does the car go? Again: faster? UP: does it brake?
3. BACK and PRINT away from a junction: does it steer, and find its lane again when let go? Near a junction: does the arrow follow the key?
4. SHUTTER: horn. M: driver's seat. Listen: does the engine follow the car, without clicks or gaps? Is the picture free of tearing?
5. POWER tap, SPEED, PRINT (now HOLD DOWN), back to DRIVE ON: hold DOWN and steer with BACK and PRINT at the same time.
6. A few minutes in the middle of town, then `.venv/bin/python tools/apxd.py logs`, kept in `logs/`: the `DRIVE:` lines have the frame rate
   (28 to 45 in the emulator), the time to draw, and the count of audio underruns (expect 0).
7. Paper in the camera. POWER tap, UP to POSTCARD, hold PRINT one second: 500 lines, about 9 s. Is it readable and the right way round, and does the
   sound come back? At any smell or smoke: POWER held 3 s once the job ends, unplug, and do not go on.
8. POWER held 3 s: the screen goes dark; let go: off.

## Left open by earlier work (from AGENTS.md)

| # | Test | What it settles |
|---|---|---|
| O1 | `0:/APPS/AUTOBOOT.TXT` with the `sdboot/` launcher | starting a program without a key press |
| O4 | Battery level | not measured; the stock read uses a BootROM routine and PE15, whose role is unknown. **Leave PE15 alone** until the routine is understood |

Closed on 2026-12-23 (owner): O2, DOOM's E1M1 finished, the map restarts (in AGENTS.md); O3, power-off from DOOM, dropped as not
interesting; O5, the emulator's stock screens match the camera's (in AGENTS.md).
I3, the interrupt vectors read from the loader, done the same day (in `re/interrupts.md`, "Read from the loader").

## USB trouble seen on 2026-12-23

Entering the loader from stock mode (`tools/camusb.py`, through the broker) worked in 2 sessions (10:27 and 10:30) and failed in the others
that morning with a timeout or an overflow error: at the first command, INQUIRY, wherever the step was recorded (not for the first failure, 10:28). It failed the same way after a full power cycle with the cable
out (10:32) and after a broker restart, and one session worked seconds after a failed one: so neither a power cycle nor a new broker is shown to help.
**Cause not found.** To try first: the card's volume was not unmounted before any of these sessions, although AGENTS.md asks for it. If macOS is
reading the card when the broker takes the interface, the camera may still be answering macOS's command (a guess that would fit both errors).
Later the same day: cable replugged, `diskutil unmountDisk` on the card first, and the R1 launch (10:35) connected at the first try. One success, so
this supports the guess and does not prove it. **Unmount the card before every session.**
At 10:42 the unmount itself was refused once: Spotlight (`mds_stores`) was indexing the card, so macOS does use it on its own after each plug-in.
Retrying a little later worked, and so did the dump session after it.
