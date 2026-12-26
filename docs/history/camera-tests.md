# Tests on the camera: history

The whole of [CAMERA-TESTS.md](../../CAMERA-TESTS.md) as it was on 2026-12-26, before it was cut down to the tests still open. Not instructions.

## Closed since

2026-12-26: all passed (the owner's word; builds and dates of the runs not noted).

- **P1**: `demo`, launched with the Python tools: colours, menu, sound, keys; then `apxd.py info`, `logs`, `reboot`; start-up, clock change, screen, tearing line, speaker, debug link
- **P3**: `launcher`: list, start a program, POWER held 2 s to come back; the kernel, reading the card
- **P8**: `doom/image/doom.elf` by hand: UP + SHUTTER + BACK or M, loading a saved game from the menu, POWER held 2 s with its gauge; the key readings, whose limits are about 4 counts apart; the way back to the launcher
- **A1**: Start a program; menu, Applications, choose one, SHUTTER; the kernel carried by the camera program loads and starts it
- **A2**: Come back; Hold POWER 2 s in that program, let go; the camera's menu returns, Applications chosen

## Closed without a result

Closed on 2026-12-26 by the owner. **Not known to have passed**: no result was given for any of them.

### Drivers

In this order, each step only if the one before works. All of it passes in the emulator.

| # | Test | What it settles |
|---|---|---|
| P2 | `demo` (colours, menu, sound, keys; then `info`, `logs`, `reboot`) with `cargo vpc launch` and `cargo vpc apxd` through the Python broker, once from the stock firmware and once from a running program | the host tools in Rust |
| P4 | `devices`: both lenses, a photo saved, the USB disk written from the Mac and ejected, the webcam opened, closed, resized, with sound; pull the card out once | sensors, card writes, USB. A webcam picture that freezes for good means that its endpoint has to be reset when it stays silent |
| P5 | `devices`: print a photo; `windup`: its sheet | printer timing |
| P6 | `media`: play a film, the microphone; then an exFAT card | playing, sound rate, exFAT |
| P7 | `cargo vpc broker` in place of `camusb.py` (needs the owner's sudo), then `cargo vpc camdump` | after this the Python tools can go |

### Camera application

Copy `rust-sdk/camera-app/build/camera.elf` and `rust-sdk/launcher/build/launcher.elf` of the same branch to the card's `APPS`.

| # | What | How | Tells |
|---|---|---|---|
| A3 | Start and leave programs again and again | menu, Applications, start a program, leave it with POWER held 2 s; twice, with another program the second time | the kernel stays good |
| A4 | Turn off | in the menu, hold POWER | the camera turns off (or goes to the launcher if that started it) |

Also not tried: what [its README](../../rust-sdk/camera-app/README.md) lists under "What differs from stock, and what is not certain".

### Installed application, with `APPS/autostart.elf` on the card (background: `re/flash-replacement.md`, "The next update")

| # | What | How | Tells |
|---|---|---|---|
| U2 | From RAM | PRINT held by a finger as the application starts | the menu, not the program |
| U3 | Installed | the starter's time comes before the wait: PRINT held at power-on, POWER let go at once | menu; with POWER held too, PRINT is not seen and the program starts |
| U4 | Installed, that card | cable plugged in with the camera off; the program left with POWER; switched off, then POWER | program; menu; program again |

### Launcher

| # | Test | What it settles |
|---|---|---|
| O1 | `0:/APPS/AUTOBOOT.TXT` with the launcher (`rust-sdk/launcher/`) | starting a program without a key press |
| O6 | Start and leave `previewr` and `devices` | the way back from them |
| O7 | Leave a program with the card in but without `launcher.elf` | the camera turns off |

### USB entry (background: `re/usb-entry.md`)

| # | Test | How | What it settles |
|---|---|---|---|
| U1 | `0xDA` with no card, sent to the undeclared endpoint 1 in webcam mode | from a microcontroller with a USB host port, or a Linux kernel module: an INQUIRY first, then `0xDA`; expect `1908:3319` about 1.3 s later | whether the loader can be reached without a card |
| U3 | A class request with wIndex `0x0500` in webcam mode (`21 01 00 00 00 05 00 00`) | from any computer; expect the camera to restart or hang until its watchdog (7 s) | that the emulator's crash is real; nothing more is expected of it |
| U2 | `0xCD` with a card | only once a harmless address has been chosen and checked in `re/stock-211646.dis`; a wrong address runs arbitrary firmware code, printer routines included | whether a program can be started without the loader |

### The chip (background: `re/cpu.md`)

- **What the cache operations do** (RAM only, a few seconds, nobody at the camera). On a buffer of our own, compared through memory copy channel 0 or 1 (RAM to RAM they work, `re/cpu.md`), which sees
  the RAM: does `0x1814` write changed lines back (we think so); does `0x1804` lose them; does `0x180c` leave the lines in the cache; do these work with
  the data cache off; does `0x2008` = 0 do anything with the instruction cache on; which of two ways is replaced. All are inferred in the emulator
  (`emu/README.md`, "What the caches hold").
- **C8, the vendor's own opcodes**: only if they are ever needed.

| # | Test | What it settles |
|---|---|---|
| O4 | Battery level | not measured; the stock read uses a BootROM routine and PE15, whose role is unknown. **Leave PE15 alone** until the routine is understood |

## Tests to run on the camera

What only the real camera can answer. RAM launches need no question while the owner's broker is running (`AGENTS.md`); the tests that ask for a go-ahead below still do. Everything here is RAM only: no flash write. Tick a test off by
moving its result, with date, build and log name, to the file it belongs to (AGENTS.md or the notes named).

### Interrupts (background: `re/interrupts.md`)

I1 to I8 are done (2026-12-23); results in `re/interrupts.md`.
Do not enable interrupts while the print head supply (PB6) is on: anything that delays the end of a strobe lengthens the heating.

### The Rust drivers, in place of the C SDK (2026-12-24)

Everything passes in the emulator, which was itself written from the C drivers in part. In this order, each step only if the one before works:

| # | Test | What it settles |
|---|---|---|
| P1 | `demo`, launched with the Python tools: colours, menu, sound, keys; then `apxd.py info`, `logs`, `reboot` | start-up, clock change, screen, tearing line, speaker, debug link |
| P2 | The same with `cargo vpc launch` and `cargo vpc apxd` through the Python broker, once from the stock firmware and once from a running program | the host tools in Rust |
| P3 | `launcher`: list, start a program, POWER held 2 s to come back | the kernel, reading the card |
| P4 | `devices`: both lenses, a photo saved, the USB disk written from the Mac and ejected, the webcam opened, closed, resized, with sound; pull the card out once | sensors, card writes, USB. The C driver reset a silent webcam endpoint once a second; ours does not: a picture that freezes for good is the sign it was needed |
| P5 | `devices`: print a photo; `windup`: its sheet | printer timing without the C code around it |
| P6 | `media`: record and play a film, the microphone; then an exFAT card | filming ran in `camera-app` (2026-12-24, build `6ccfbc0d2634f83d`: films of 12, 26 and 12 s, 17 pictures a second, one wait of 251 ms, the others 91 ms at most, no card error); still to do: playing, sound rate, exFAT |
| P8 | (ran, 2026-12-24: the nine levels, their loading times, saving, a recorded game: `doom/image/README.md`) `doom/image/doom.elf` by hand: UP + SHUTTER + BACK or M, loading a saved game from the menu, POWER held 2 s with its gauge | the key readings, whose limits are about 4 counts apart; the way back to the launcher |
| P7 | `cargo vpc broker` in place of `camusb.py` (needs the owner's sudo), then `cargo vpc camdump` | after this the Python tools can go |

### The CPU itself (background: `re/cpu.md`)

C1 to C7 **done on 2026-12-23**: `re/cpu.md`. Left: C8, the vendor's own opcodes, only if they are ever needed (`c-programs/cputests/run.py --cust`, in Git up to commit `66027d4`).
Launching from stock mode worked every time that day; sending a running image back to the loader is what left the camera black (last section).

- **What the cache operations do** (RAM only, a few seconds, nobody at the camera). On a buffer of our own, compared through memory copy channel 0 or 1 (RAM to RAM they work, `re/cpu.md`), which sees
  the RAM: does `0x1814` write changed lines back (we think so); does `0x1804` lose them; does `0x180c` leave the lines in the cache; do these work with
  the data cache off; does `0x2008` = 0 do anything with the instruction cache on; which of two ways is replaced. All are inferred in the emulator
  (`emu/README.md`, "What the caches hold").

### USB entry (background: `re/usb-entry.md`)

| # | Test | How | What it settles |
|---|---|---|---|
| U1 | `0xDA` with no card, sent to the undeclared endpoint 1 in webcam mode | from a microcontroller with a USB host port, or a Linux kernel module: an INQUIRY first, then `0xDA`; expect `1908:3319` about 1.3 s later | whether the loader can be reached without a card |
| U3 | A class request with wIndex `0x0500` in webcam mode (`21 01 00 00 00 05 00 00`) | from any computer; expect the camera to restart or hang until its watchdog (7 s) | that the emulator's crash is real; nothing more is expected of it |
| U2 | `0xCD` with a card | only once a harmless address has been chosen and checked in `re/stock-211646.dis`; a wrong address runs arbitrary firmware code, printer routines included | whether a program can be started without the loader |

### Stock video player (background: `re/video-parser.md`)

V3 and V4 done (2026-12-23 and 24): results in `re/video-codelaunch.md`. V1 and V2, the plain test files of `re/video/mkavi.py`, were dropped
without being run: the clips of V3 already showed that the camera takes our files and that the overflow reaches the stack.

### Rust device bindings

R1 and R2 done, 2026-12-23: `rust-sdk/devices/README.md`, `rust-sdk/pd1000/README.md` ("On the camera").

### Sunday Drive

D1 done, 2026-12-23, build `f1c0a1d16afd47e5` (French, UP goes, DOWN brakes): the owner drove it and printed the postcard, "everything works".
Figures from its log: `rust-sdk/drive/README.md`, "On the camera".

### Camera application

Ran 2026-12-24, build `fc8f41c8abb83cb6`: results in `rust-sdk/camera-app/README.md`, "On the camera"; no hiss on any resume
(owner, by ear, 15:17 to 15:20). The Applications page has not run on the camera:

Copy `rust-sdk/camera-app/build/camera.elf` and `rust-sdk/launcher/build/launcher.elf` of the same branch to the card's `APPS`.

| # | What | How | Tells |
|---|---|---|---|
| A1 | Start a program | menu, Applications, choose one, SHUTTER | the kernel carried by the camera program loads and starts it |
| A2 | Come back | Hold POWER 2 s in that program, let go | the camera's menu returns, Applications chosen |
| A3 | Again, and another program | A1, A2 twice more | the kernel stays good |
| A4 | Turn off | in the menu, hold POWER | the camera turns off (or goes to the launcher if that started it) |

### To the USB loader after a start from the flash (background: `re/cold-start.md`)

**Done, 2026-12-25: from the corrected application the loader answered in 1.09 s.** The one before it (`23bc932089652388`) does not reach the loader. The corrected hand-over can be tried with no flash
write, since a program started from Applications is given the same stack as the one in the flash:

| # | What | How | Tells |
|---|---|---|---|
| L1 | The copy of the ROM's stack | camera on from the flash, plugged in: `.venv/bin/python tools/apxd.py read 0x1e6c 256` (if the debug link answers in that state) | first word between `4000` and `4f68`: the bootstrap's copy is there, and what the fix will use |
| L2 | The corrected program on the card | `.venv/bin/python tools/camput.py --who SESSION rust-sdk/camera-app/build/camera.elf /APPS` (branch `check/loader-fix`, build `d444d65bcc57c70e`) | compared after writing |
| L3 | Start it | menu, Applications, `camera`, SHUTTER | the same menu again, now the corrected build running from RAM |
| L4 | To the loader | `.venv/bin/python tools/ramlaunch.py --who SESSION --what "loader fix" rust-sdk/demo/build/demo.elf` | **`1908:3319` usable within a second or two and the demo starts**: fixed. Six seconds of nothing and the flash's application again: not this cause |
| L5 | Without the fix, as a control | power off and on, then L4 at once | fails as on 2026-12-25 |

### The update with the wait before autostart.elf (background: `re/flash-replacement.md`, "The next update")

| # | What | How | Tells |
|---|---|---|---|
| U1 | From RAM, `camera.elf` build `4441dd8260715fb6` | menu, a photo, a program started and left, switched off | the update as a whole; the wait itself ran on the camera in another build of the same sources (10 times out of 10) **Done, 2026-12-25** |
| U2 | From RAM, a card with `APPS/autostart.elf` | started alone; with PRINT held; `tools/camtest.py --who SESSION stay` | program; menu; menu **Done, 2026-12-25, but for PRINT held by a finger** |
| U3 | Installed | the starter's time comes before the wait: PRINT held at power-on, POWER let go at once | menu; with POWER held too, PRINT is not seen and the program starts |
| U4 | Installed, that card | cable plugged in with the camera off; the program left with POWER; switched off, then POWER | program; menu; program again |

### Back to the launcher

L1 to L3 done, 2026-12-24, launcher build `25937a2b927931bd` (owner): what was tried is in `rust-sdk/launcher/README.md`. Not tried: `previewr` and `devices`,
the card in but without `launcher.elf`.

### Left open by earlier work (from docs/history/HISTORY.md)

| # | Test | What it settles |
|---|---|---|
| O1 | `0:/APPS/AUTOBOOT.TXT` with the launcher (`rust-sdk/launcher/`) | starting a program without a key press |
| O4 | Battery level | not measured; the stock read uses a BootROM routine and PE15, whose role is unknown. **Leave PE15 alone** until the routine is understood |

Closed on 2026-12-23 (owner): O2, DOOM's E1M1 finished, the map restarts (in docs/history/HISTORY.md); O3, power-off from DOOM, dropped as not
interesting; O5, the emulator's stock screens match the camera's (in docs/history/HISTORY.md).
I3, the interrupt vectors read from the loader, done the same day (in `re/interrupts.md`, "Read from the loader").

### USB trouble seen on 2026-12-23

Entering the loader from stock mode (`tools/camusb.py`, through the broker) worked in 2 sessions (10:27 and 10:30) and failed in the others
that morning with a timeout or an overflow error: at the first command, INQUIRY, wherever the step was recorded (not for the first failure, 10:28). It failed the same way after a full power cycle with the cable
out (10:32) and after a broker restart, and one session worked seconds after a failed one: so neither a power cycle nor a new broker is shown to help.
**Cause not found.** To try first: the card's volume was not unmounted before any of these sessions, although AGENTS.md asks for it. If macOS is
reading the card when the broker takes the interface, the camera may still be answering macOS's command (a guess that would fit both errors).
Later the same day: cable replugged, `diskutil unmountDisk` on the card first, and the R1 launch (10:35) connected at the first try. One success, so
this supports the guess and does not prove it. **Unmount the card before every session.**
At 10:42 the unmount itself was refused once: Spotlight (`mds_stores`) was indexing the card, so macOS does use it on its own after each plug-in.
Retrying a little later worked, and so did the dump session after it.

### Black screen, fixed with the reset hole (2026-12-23)

At 15:06 the running `irqtests` image was sent back to the loader, to start `cputests`. The loader appeared but never became usable, then the
camera left USB. Nothing had been uploaded, and no log shows a write to the flash. Afterwards the screen stayed black. These did **not** help:
replugging, holding POWER for 15 s, another cable. On both ports of the Mac, macOS noticed a device and failed to identify it
(`createDevice: failed to create device`, then `persistent enumeration failures`). Pressing the button in the camera's reset hole brought the
stock firmware back at once (`1908:3282`, then `0219:3280` with the card), so the flash was intact.
**Cause not proven.** Likely: the processor or the power chip was stuck, and the battery kept it so through every unplugging (the power chip keeps
its registers while the battery or USB is connected: `re/soc/spi-boot-recovery.md`). **Try the reset hole first** next time.

The same evening the camera, switched on with the cable already in, twice showed `1908:3282` (no usable card) although its card was in place; it
mounted only when switched on first and plugged in after. After a press in the reset hole this was gone (owner). So a state that survived
switching off and unplugging was the cause, which again fits the power chip's registers; which one, and what set it, is not known.
