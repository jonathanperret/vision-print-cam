# Tests to run on the camera

What only the real camera can answer. RAM launches need no question while the owner's broker is running (`AGENTS.md`); the tests that ask for a go-ahead below still do. Everything here is RAM only: no flash write (V2 and V3 carry a risk of one, see there). Tick a test off by
moving its result, with date, build and log name, to the file it belongs to (AGENTS.md or the notes named).

## Interrupts (background: `re/interrupts.md`)

I1 to I8 are done (2026-12-23); results in `re/interrupts.md`.
Do not enable interrupts while the print head supply (PB6) is on: anything that delays the end of a strobe lengthens the heating.

## The CPU itself (background: `re/cpu.md`)

C1 to C7 **done on 2026-12-23**: `re/cpu.md`. Left: C8, the vendor's own opcodes, only if they are ever needed (`c-programs/cputests/run.py --cust`, in Git up to commit `66027d4`).
Launching from stock mode worked every time that day; sending a running image back to the loader is what left the camera black (last section).

## USB entry (background: `re/usb-entry.md`)

| # | Test | How | What it settles |
|---|---|---|---|
| U1 | `0xDA` with no card, sent to the undeclared endpoint 1 in webcam mode | from a microcontroller with a USB host port, or a Linux kernel module: an INQUIRY first, then `0xDA`; expect `1908:3319` about 1.3 s later | whether the loader can be reached without a card |
| U3 | A class request with wIndex `0x0500` in webcam mode (`21 01 00 00 00 05 00 00`) | from any computer; expect the camera to restart or hang until its watchdog (7 s) | that the emulator's crash is real; nothing more is expected of it |
| U2 | `0xCD` with a card | only once a harmless address has been chosen and checked in `re/stock-211646.dis`; a wrong address runs arbitrary firmware code, printer routines included | whether a program can be started without the loader |

## Stock video player (background: `re/video-parser.md`)

No image of ours runs here: the stock firmware plays test files from the card. Make them with `python3 re/video/mkavi.py OUTDIR` and copy one
at a time to `VIDEO/MOV00001.AVI`. **Use a spare small FAT32 card, not the owner's**: a crash could damage its contents. Check that `dumps/stock-flash.bin` is at
hand, and take the paper out.

| # | Test | How | What it settles |
|---|---|---|---|
| V1 | `ok`, then `neg` | Play Back page, SHUTTER to play. `ok` should play (a red block moving on blue); `neg` should freeze or restart the camera when the page opens. Neither overwrites memory. Power off and take the card out to recover | that the camera takes our files, and that its parser behaves as in the emulator |
| V2 | `stack` | only after V1, and **with the owner's explicit go-ahead for this test**: open the Play Back page, expect a freeze or restart; power off at once if anything else happens | that the overflow reaches the stack on the camera. **Risk**: after the overflow the firmware runs with damaged memory, and it contains flash-write and printer routines. The emulator stopped at a fault first; the camera may not. Dump the flash afterwards (`tools/camdump.py`) and compare: the settings sector `0x1f8000` may differ, the rest should not |
| V3 | the code-launch AVI (`re/video/mkcodelaunch.py`, `re/video-codelaunch.md`) | **Done 2026-12-23** (owner). The draw build (`mkcodelaunch.py` default) as `MOV00001.AVI` froze 1–2 s on opening Play Back then **rebooted** (no bands); the watchdog-safe `mkcodelaunch.py --marker` build then **froze the menu for a minute or two without rebooting = our own code running confirmed** (reset button to recover). So the redirect lands and the three constants (`CODE_ADDR`, `RETURN_SLOT`, frame buffer) transfer unchanged — no need to re-derive them. The band-draw (compositor) does **not** transfer. `mkcodelaunch.py --lamp` then **lit the lamp on the camera** (our code calls the stock GPIO routines and drives PB0, staying frozen) — a visible proof that avoids the compositor. Then `re/video/mklaunch.py` **launched a full image of ours — the Rust `demo` — on the camera, flawlessly** (its menu drew and the keys worked), which **solves the screen** (our images drive the real LCD); the one hardware need was the timer-control write-poll loop (`clock.c` `apx_clock_prepare_spi`), since a single `0x9800` write is dropped on the 32 kHz domain and rebooted the camera on the first try. Details in `re/video-codelaunch.md`. Still **higher risk**; keep the owner's explicit go-ahead and power off at the first unexpected behaviour | **Settled**: finding 1 runs our code from RAM on the real camera, not only in `emu`, from a card file with no flash write and no loader. **Done**: a useful, visible result — the Rust `demo` boots on the camera this way, with its screen and keys working. **Risk**: on success the camera runs our code with interrupts off (needs a power/reset recovery); on failure, damaged memory near the flash-write and printer routines. Power off at the first unexpected behaviour; dump and compare the flash afterwards |

## PA7: the UART on no pin

| # | Test | What it settles |
|---|---|---|
| L1 | any program of ours built since this change, e.g. `rust-sdk/devices/`: watch the status LED while it runs, then print (with paper, and once without) and look again | that the blue stays off while idle and after a print (it may stay lit after "no paper"), that the paper sensor still reads, and that nothing is slower for the UART having no pin (`apxtool debug uart info`: `timeouts` should be 0; if not, the transmitter does not finish without a pin). Emulator only so far |

## Rust device bindings

| # | Test | What it settles |
|---|---|---|
| R2 | `rust-sdk/pd1000/`, the build in Git (`7ff302303b9fe4c8`) | the sensor code in Rust with this game's own frame handling: live picture, a shot, its print, the other lens (BACK held), power-off. The same sensor code ran in `devices` on 2026-12-23; the printer code is the Rust port too |

## Sunday Drive

D1 done, 2026-12-23, build `f1c0a1d16afd47e5` (French, UP goes, DOWN brakes): the owner drove it and printed the postcard, "everything works".
Figures from its log: `rust-sdk/drive/README.md`, "On the camera".

## Left open by earlier work (from HISTORY.md)

| # | Test | What it settles |
|---|---|---|
| O1 | `0:/APPS/AUTOBOOT.TXT` with the `sdboot/` launcher | starting a program without a key press |
| O4 | Battery level | not measured; the stock read uses a BootROM routine and PE15, whose role is unknown. **Leave PE15 alone** until the routine is understood |

Closed on 2026-12-23 (owner): O2, DOOM's E1M1 finished, the map restarts (in HISTORY.md); O3, power-off from DOOM, dropped as not
interesting; O5, the emulator's stock screens match the camera's (in HISTORY.md).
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

## Black screen, fixed with the reset hole (2026-12-23)

At 15:06 the running `irqtests` image was sent back to the loader, to start `cputests`. The loader appeared but never became usable, then the
camera left USB. Nothing had been uploaded, and no log shows a write to the flash. Afterwards the screen stayed black. These did **not** help:
replugging, holding POWER for 15 s, another cable. On both ports of the Mac, macOS noticed a device and failed to identify it
(`createDevice: failed to create device`, then `persistent enumeration failures`). Pressing the button in the camera's reset hole brought the
stock firmware back at once (`1908:3282`, then `0219:3280` with the card), so the flash was intact.
**Cause not proven.** Likely: the processor or the power chip was stuck, and the battery kept it so through every unplugging (the power chip keeps
its registers while the battery or USB is connected: `appotech-sdk/research/spi-boot-recovery.md`). **Try the reset hole first** next time.

The same evening the camera, switched on with the cable already in, twice showed `1908:3282` (no usable card) although its card was in place; it
mounted only when switched on first and plugged in after. After a press in the reset hole this was gone (owner). So a state that survived
switching off and unplugging was the cause, which again fits the power chip's registers; which one, and what set it, is not known.
