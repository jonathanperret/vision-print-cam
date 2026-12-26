# Tests to run on the camera

What only the real camera can answer, and is still open. Results, and the tests already done or dropped: [docs/history/camera-tests.md](docs/history/camera-tests.md).

## Before a test

- The rules of [AGENTS.md](AGENTS.md) hold: claim the camera, unmount its card before every USB session, no flash write without the owner's go-ahead. Everything here runs from RAM.
- Do not enable interrupts while the print head supply (PB6) is on: anything that delays the end of a strobe lengthens the heating.
- When a test is done, take it out of this file and put its result, with date, build and log name, in the history of the folder it is about (`docs/history/`), or in `re/` for the hardware.

## Drivers

In this order, each step only if the one before works. All of it passes in the emulator.

| # | Test | What it settles |
|---|---|---|
| P1 | `demo`, launched with the Python tools: colours, menu, sound, keys; then `apxd.py info`, `logs`, `reboot` | start-up, clock change, screen, tearing line, speaker, debug link |
| P2 | The same with `cargo vpc launch` and `cargo vpc apxd` through the Python broker, once from the stock firmware and once from a running program | the host tools in Rust |
| P3 | `launcher`: list, start a program, POWER held 2 s to come back | the kernel, reading the card |
| P4 | `devices`: both lenses, a photo saved, the USB disk written from the Mac and ejected, the webcam opened, closed, resized, with sound; pull the card out once | sensors, card writes, USB. A webcam picture that freezes for good means that its endpoint has to be reset when it stays silent |
| P5 | `devices`: print a photo; `windup`: its sheet | printer timing |
| P6 | `media`: play a film, the microphone; then an exFAT card | playing, sound rate, exFAT |
| P7 | `cargo vpc broker` in place of `camusb.py` (needs the owner's sudo), then `cargo vpc camdump` | after this the Python tools can go |
| P8 | `doom/image/doom.elf` by hand: UP + SHUTTER + BACK or M, loading a saved game from the menu, POWER held 2 s with its gauge | the key readings, whose limits are about 4 counts apart; the way back to the launcher |

## Camera application

Copy `rust-sdk/camera-app/build/camera.elf` and `rust-sdk/launcher/build/launcher.elf` of the same branch to the card's `APPS`.

| # | What | How | Tells |
|---|---|---|---|
| A1 | Start a program | menu, Applications, choose one, SHUTTER | the kernel carried by the camera program loads and starts it |
| A2 | Come back | Hold POWER 2 s in that program, let go | the camera's menu returns, Applications chosen |
| A3 | Again, and another program | A1, A2 twice more | the kernel stays good |
| A4 | Turn off | in the menu, hold POWER | the camera turns off (or goes to the launcher if that started it) |

Also not tried: what [its README](rust-sdk/camera-app/README.md) lists under "What differs from stock, and what is not certain".

## Installed application, with `APPS/autostart.elf` on the card (background: `re/flash-replacement.md`, "The next update")

| # | What | How | Tells |
|---|---|---|---|
| U2 | From RAM | PRINT held by a finger as the application starts | the menu, not the program |
| U3 | Installed | the starter's time comes before the wait: PRINT held at power-on, POWER let go at once | menu; with POWER held too, PRINT is not seen and the program starts |
| U4 | Installed, that card | cable plugged in with the camera off; the program left with POWER; switched off, then POWER | program; menu; program again |

## Launcher

| # | Test | What it settles |
|---|---|---|
| O1 | `0:/APPS/AUTOBOOT.TXT` with the launcher (`rust-sdk/launcher/`) | starting a program without a key press |
| O6 | Start and leave `previewr` and `devices` | the way back from them |
| O7 | Leave a program with the card in but without `launcher.elf` | the camera turns off |

## USB entry (background: `re/usb-entry.md`)

| # | Test | How | What it settles |
|---|---|---|---|
| U1 | `0xDA` with no card, sent to the undeclared endpoint 1 in webcam mode | from a microcontroller with a USB host port, or a Linux kernel module: an INQUIRY first, then `0xDA`; expect `1908:3319` about 1.3 s later | whether the loader can be reached without a card |
| U3 | A class request with wIndex `0x0500` in webcam mode (`21 01 00 00 00 05 00 00`) | from any computer; expect the camera to restart or hang until its watchdog (7 s) | that the emulator's crash is real; nothing more is expected of it |
| U2 | `0xCD` with a card | only once a harmless address has been chosen and checked in `re/stock-211646.dis`; a wrong address runs arbitrary firmware code, printer routines included | whether a program can be started without the loader |

## The chip (background: `re/cpu.md`)

- **What the cache operations do** (RAM only, a few seconds, nobody at the camera). On a buffer of our own, compared through memory copy channel 0 or 1 (RAM to RAM they work, `re/cpu.md`), which sees
  the RAM: does `0x1814` write changed lines back (we think so); does `0x1804` lose them; does `0x180c` leave the lines in the cache; do these work with
  the data cache off; does `0x2008` = 0 do anything with the instruction cache on; which of two ways is replaced. All are inferred in the emulator
  (`emu/README.md`, "What the caches hold").
- **C8, the vendor's own opcodes**: only if they are ever needed.

| # | Test | What it settles |
|---|---|---|
| O4 | Battery level | not measured; the stock read uses a BootROM routine and PE15, whose role is unknown. **Leave PE15 alone** until the routine is understood |

## When something goes wrong

### USB: a timeout or an overflow at the first command

Unmount the card (`diskutil unmountDisk`) and try again: the computer may still be reading it. If the unmount is refused, the computer is indexing the card; retry a little later.
A power cycle or a new broker has not been shown to help. The cause is not proven.

### Black screen

If the camera leaves USB and its screen stays black, press the **reset button in its small hole** first. Replugging, holding POWER for 15 s and another cable did not help.
Do the same if a camera with its card in shows up as `1908:3282` (no usable card) when it is switched on with the cable already in. Likely, not proven: the power chip keeps a bad state for as
long as the battery or USB feeds it (`re/soc/spi-boot-recovery.md`).
