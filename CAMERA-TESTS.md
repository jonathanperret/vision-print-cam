# Tests to run on the camera

What only the real camera can answer. **Ask the owner before each session.** Everything here is RAM only: no flash write (V2 and V3 carry a risk of one, see there). Tick a test off by
moving its result, with date, build and log name, to the file it belongs to (AGENTS.md or the notes named).

## Interrupts (background: `re/interrupts.md`)

An SPR read outside the implemented set does not raise an exception on this chip: the CPU stalls and the watchdog resets it (SDK
`research/spi-boot-recovery.md`, sister camera). So read the risky ones last, one at a time, logging before each read.

| # | Test | How | What it settles |
|---|---|---|---|
| I1 | Read `0x4804`, `0x4800`, `0x480c` | read-only, first thing in a RAM image, before the SDK masks anything; the stock firmware reads or read-modify-writes all three | which lines go to `0x50` by default; what "none pending" reads as. If bit 7 is set the value was inherited from the stock firmware, which sets it |
| I2 | Read `0x11` and `0x18` before and after a compare | read-only | whether `0x18` is the status register, an alias, or a separate enable register |
| I3 | Read SRAM `0x00..0xff` and BootROM `0x100000..0x1003ff` from the loader | read-only, loader memory reads | the vectors the ROM installs; whether its first 1 KiB is really hidden |
| I4 | One timer interrupt through vector `0x50` | small image: known values in all registers and the flags, own stub that dumps everything to memory, one shot, then masked. Printer untouched, PA9 driven low first | what the hardware saves, state of the enable bits on entry, whether `l.rfe` restores them and the flags |
| I5 | The same through vector `0x80` | as I4, line routed by `0x4804` | whether the CPU switches register sets there (the stock stub saves only r9, EPCR, ESR), and whether r1 switches too |
| I6 | Read the shadow registers (`0x400` up) and the configuration registers | **may stall and reset**; last | whether an RTOS can reach the other register set |
| I7 | Two lines pending at once; an interrupt re-enabled inside a handler | after I4 and I5 | priority, nesting |
| I8 | Latency and longest masked time, with DMA to the screen running | tick counter in the stub | whether sound, keys and capture can move to interrupts |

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

## Rust device bindings

| # | Test | What it settles |
|---|---|---|
| R1 | `rust-sdk/devices/`, build `f46c853cb2aa6f7b` (steps below); so far emulator only | the safe Rust layer on real hardware: flash read by an image of ours, card used while the sensors run, photo saved, photo and text printed |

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
7. Wait five seconds; PRINT: a photo, as printer5 prints them.
8. `tools/apxd.py logs` again and keep it in `logs/` (it has the saving time and each job's pulses and temperatures).
9. POWER held 3 s: off. Then look at the two BMP files on a computer, and that the card's other files are intact.

## Left open by earlier work (from AGENTS.md)

| # | Test | What it settles |
|---|---|---|
| O1 | `0:/APPS/AUTOBOOT.TXT` with the `sdboot/` launcher | starting a program without a key press |
| O2 | DOOM: finish E1M1 | that the map restarts instead of rebooting to the stock firmware |
| O3 | DOOM: hold POWER 3 s | power-off from our code |
| O4 | Battery level | not measured; the stock read uses a BootROM routine and PE15, whose role is unknown. **Leave PE15 alone** until the routine is understood |
| O5 | Screenshots of the stock menus, by photographing the camera | whether the emulator's stock screens match |
