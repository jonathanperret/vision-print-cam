# camera-app: the camera's own application, in Rust

The stock firmware's functions on `apx`. `build/camera.elf`, from the launcher or over USB
(`tools/ramlaunch.py rust-sdk/camera-app/build/camera.elf`).

| Where | Keys |
|---|---|
| Menu | UP, DOWN choose; SHUTTER opens. Photo, Video, Play back, Applications, Clock, Settings, Computer; the last can be chosen with a computer on USB: it leads to the card as a disk and the webcam |
| Clock | SHUTTER sets the alarm (in it: UP, DOWN the value, SHUTTER the next one, BACK or M saves); M the date and time; BACK menu |
| Ringing | SHUTTER stops; UP, DOWN, BACK, M, PRINT: again in 9 minutes |
| Applications | UP, DOWN choose a program; SHUTTER starts it; BACK or M menu |
| Webcam | M the other lens; UP, DOWN the longest exposure; BACK menu |
| Printing | BACK or POWER stops the print (the paper is still fed out) |
| Video | SHUTTER start and stop (BACK stops too); M the other lens; UP, DOWN the longest exposure; BACK menu |
| Photo | SHUTTER take a photo; PRINT printing on or off; M the other lens (when released), held 0.7 s HDR on or off; UP, DOWN zoom (hold for more); BACK menu |
| Settings | UP, DOWN choose; SHUTTER opens a choice and confirms it; BACK or M goes back |
| Anywhere | UP and DOWN held repeat (`apx::Repeat`): zoom, lists, date fields |
| Anywhere | POWER held 2 s (a gauge fills up on the screen): back to the card launcher if it started the program, else off. In a program started from Applications, POWER held comes back to this menu. With the screen saver on, the next key only wakes the screen |

The Photo page has the sensor give 640 x 480 pictures all the time (`Camera::poll_zoomed`), and SHUTTER takes the one on the
screen (`Camera::shoot`): a white frame says so, and the live picture goes on. Each press takes a photo: it is encoded at once
(`apx::jpeg`, quality 90, with the date of that moment in Exif if the clock is set) into a queue in RAM (576 KB on the heap:
9 photos of 64 KB, about 13 as they mostly are), and the queue is written to `/PHOTO/PHOnnnnn.JPG` in the order of the
presses, 4 KB at a time between live pictures. The status bar shows how many are left. A press is refused only when the queue is
full. Before a print, play back, the USB disk and power-off, the queue is written out; if the card fails, the screen says how
many photos were lost. The log names a card step over 30 ms, and gives the longest wait between two live pictures around each
shot (a zoomed photo takes longer: it is enlarged by computation). With
printing on, the file is written first, then the print starts: the photo shows dimmed, with BACK's picture and a stop sign
above it, and is uncovered as the paper comes out; a picture of the paper being torn off follows. Nothing on the screen names a
key in words: its symbol is shown (`apx::keyicon`; `ui::text` takes its markers).
Settings are kept in `/CAMERA.CFG`; without a card they last until the camera is off. The card is looked for at the start, on
changing page and when a photo is saved.

**HDR** (off by default; `hdr=1` in the settings file, "HDR photos" in the settings, or M held on the Photo page; "HDR" then shows in the
status bar) makes each photo of three, two stops apart (`Camera::take_hdr`, [../bracket/README.md](../bracket/README.md)): "Hold still" for the
shots, the shutter's sound when they are done, "Please wait" for the merge, about 1.4 s. It is saved, dated, zoomed and printed as any photo. It needs
760 KB of the heap, so the queue's memory is given back for that time (`Store::without_queue`): an HDR photo waits until those before it are written.
In this application: emulator only so far, whose pictures do not change with the exposure.

**Video** films 640 x 480 with sound into `/VIDEO/MOVnnnnn.AVI` (`apx::avi`, `apx::mic`); while it records, the program does
nothing else. UP and DOWN choose the longest exposure (`apx::exposure`). With "loop recording" at 1, 5 or 10 minutes the film
goes on in pieces, and when the card is full the oldest film is deleted.

**Play back** shows the card's photos and films, the newest first (any JPEG in `/PHOTO` and AVI in `/VIDEO`; our photos and
films share their numbers, which give the order, as the card's files have no dates): DOWN older, UP newer, PRINT prints a photo,
SHUTTER plays a film (SHUTTER pauses, BACK stops; UP forward and DOWN back, 5 s a press,
and held they run through it, silently, faster and faster), M deletes after asking, BACK leaves. A film without a picture (a
recording cut off at its start) is shown as empty, a file that is no film as unreadable; "card error" is for a card that does not
answer. A recording that ends before its first picture leaves no file.

**Webcam** is `apx::webcam`, the camera and microphone for the computer, with the live picture on the screen too and a red dot
while pictures arrive there. It borrows the photo queue's memory (written out first). Leaving the page, or unplugging, goes back
to the menu.

**The log** has the time since the start on each line, and is also kept on the card, `/CAMERA.LOG`, so that it can be read
on a computer after the fact: what is new is added a few seconds after the last key, after a print that failed, and before
power-off; never during a print or a recording. At 64 KB it becomes `/CAMERA.OLD` and a new one starts.

**A print** is asked of the driver first (a feed of no line: pins, camera stopped, paper, temperature; nothing heats or moves),
and only then does the screen show it. A failure says why, with a short code: `PIN` a printer pin not as it should be, `CAM`
the sensors still writing, `LCD` the screen's transfer stuck, `THM` the head's temperature not read, `TIM` stopped after 19.5 s,
`STB` the strobe or supply, `INIT` no printer at the start.

**Settings** ends with "format card" (asked first, Cancel chosen): FAT or FAT32 by the card's size, the settings written back. The keys' calibration is written back too.

**Calibrate keys** (settings) (`src/calibrate.rs`, on `apx::calibrator`) asks for the six keys, then four pairs with UP,
and writes `/KEYS.CFG`, which the games read; then the keys can be tried. A pair not held properly within 30 seconds is left out, and computed from the single keys. A short press of POWER leaves it. This page: in the emulator only so far;
the same code ran on the camera in the program `keycal` (2026-12-25; removed since, in Git up to `74b2dfa`).

## On the camera

2026-12-24, build `fc8f41c8abb83cb6`, driven from the computer (`tools/camtest.py`): `tests/tour.cam` passed whole (54 steps:
photo, zoom, a 10 s film played back, a print of 512 lines with no refused temperature reading), and in a film DOWN held to
the start, pause then UP, resume and UP held to the end. Each resume started with a whole block of sound, with no underrun.
The computer showed one disk after two refreshes. The film: 204 frames in 10.2 s, the longest wait between two pictures
499 ms and the longest card write 364 ms.

Not recorded as run on the camera: formatting, this program's webcam page, setting the clock.

**The noise on resume** (a short hiss, heard by the owner with earlier builds, the last `b742d484d92090d9`): gone by ear. The
owner listened to build `fc8f41c8abb83cb6` on the camera (2026-12-24, 15:17 to 15:20): no hiss on any resume. The cause stays a
**hypothesis**: the next block of sound was queued right after a shortened first one was started, the DMA took its length for the
first block's, and read past the end. Resume starts with a whole block and queues the next once the DMA is seen running.

## Clock and alarm

One alarm: a time, on or off, and days of the week (none chosen: once) (`src/horloge.rs`). It rings with the screen lit and a
tune that grows over a minute, whatever the volume of the settings. Unanswered for 2 minutes it snoozes by itself, three times at
most. Stopped with SHUTTER, it prints a ticket, once: the greeting, the day and time, and a sun, the last photo or nothing
(Settings). No ticket while it rings, none without paper or with a low battery.

The application is meant to be in the flash. The power chip's alarm is set (`apx::alarm`), for the next time only, and switches
a camera that was turned off back on; so the camera turns itself off when unused, alarm or not (never while it rings). Run from
RAM, a camera that is off wakes into the stock firmware instead. At its start the program rings if the clock is within three
minutes past the alarm's time, or a snooze's, unless the alarm was stopped or set since (`alarm-done`, `alarm-snooze` in the
settings file). Within ten minutes if the chip's alarm was pending when the program started (`jt5295::cold::alarm_at_start`); whether
that bit is still there after the alarm has switched the camera on is not known. The settings are on the card: without the card
there is no alarm.

It cannot ring while a program started from Applications runs: one chosen within two hours before it is asked about first
(SHUTTER starts it, BACK stays).

`tests/alarm.py` sets the alarm a minute ahead on the camera, waits for it and stops it.

## Applications

The list is every `.elf` of the card's `APPS` folder but `camera.elf` and `launcher.elf` (from the flash, `camera.elf` is in it), with the programs' own pictures (the
ones the launcher shows), four to a screen (`src/apps.rs`). The start is the card launcher's: this program carries the
launcher's kernel as data (`../launcher/build/kernel.bin`, about 21 KB), puts it at `0x023f9000` when a program is chosen, and
starts the program with the same code as the launcher (`../launcher/src/kernel.rs`), after putting away what it had running
(`jt5295`'s `end::stop`, as for every program that ends). So a program gets the camera in the same state from both. A file that fails the kernel's check is not
started and the page says so.

**Hidden programs.** A program of `APPS` whose file ends in `.hidden` in place of `.elf` is not listed. UP UP DOWN DOWN UP DOWN UP
DOWN on the page (the selection moves meanwhile) adds all of them to the list and chooses the first, until the page is left: after
a program ends, the keys are asked for again. A file that is not a program for this camera is left out. The card launcher never lists them.

Where the end of the program leads depends on how this program was come by:

- **From the card or over USB**: `APPS/camera.elf`, and if the card does not have it (or it is damaged), `APPS/launcher.elf`,
  which must hold the same kernel; with neither, a restart, into what the flash holds. So for the return the card needs this
  program as `APPS/camera.elf`. If it had been started by a launcher with another kernel and a start fails, POWER held turns the
  camera off.
- **From the flash**: the starter enters it with r7 = `SPIB` (`jt5295`'s `rt::from_flash`). At the end of a program the kernel unpacks
  the application from the flash again, whatever the card holds, without a restart (`../launcher/README.md`, "The loader"; emulator only
  so far); if that fails, or after a program built before 2026-12-25, the camera restarts.
  The list then shows `APPS/camera.elf` too, to try a newer one; that one, and what it starts, also end in the flash's.

Meanwhile the screen says "Retour au menu..." over the program's last picture, in the application's language (from the card too): in the
emulator 1.1 s from the end of POWER's two seconds to the menu, where the restart took 3.4 s of dark screen.

Back from a program, the menu has Applications chosen. After a restart this rests on the kernel's note in the RAM living through
it, which has not been seen on the camera; without it the menu is as at power-on. To be seen there too: that the camera stays on
through the restart. The emulator carries the restart out with `--restart` (and `--from-flash` for the r7).

**A program that starts by itself**: if the card has `APPS/autostart.elf` (in any letter case), the application starts it in place
of its menu, for whoever tries a program again and again; the log says `camera: autostart: ...` either way. Not with PRINT held when
the application starts or in the second after (0.7 s if no computer is there), by a finger or by a computer:
`tools/camtest.py --who SESSION stay` restarts the camera and keeps the menu (the call-off itself ran on the camera,
10 times out of 10, with the application in the RAM, 2026-12-25; it is asked for before the camera becomes a disk, or the computer sees it too late). And not on the way back from a program, so leaving it leads to the menu (`App::autostart` in `src/main.rs`).
One that cannot be started leaves the Applications page saying so. The way back is known by the kernel's note, as above: after a
restart that the RAM would not keep, the program would start again each time it is left, until PRINT is held or the card is taken
out. Emulator only: from the RAM, and from a flash image through a restart.

## What differs from stock, and what is not certain

- **Zoom** runs from 1.0 to 4.0 in tenths. The live picture is made from the middle of the sensor's
  640 x 480 by the CPU, and the photo is that middle enlarged (bilinear, in quarters of a pixel). Stock shows up to 8.0X, with a
  bar and brackets; we stop where there is still something to see, and show four corners moving out as the zoom grows.
- **Density** starts at High, what this camera's own settings had (its flash dump), so that prints are as dark as they were.
  The stock firmware's "Default setting" chooses Normal (and dots). `CAMERA.CFG` on the card keeps the density it was written
  with. At High a nearly black photo takes about 18 s of head supply (17.8 s in the emulator), so `apx` stops at 19.5 s here
  and not at 18; the pulses are stock's, which has no limit.
- **Printing** takes 13 to 16 s. Between two lines, with the strobe low, `apx` calls a function of the program's
  (`Printer::print_with`): it reads the keys and uncovers a few columns of the photo, about 1 ms, and is told not to draw
  when the job is heading past 18.5 s. Pulses and their lengths are unchanged. The screen driver therefore writes, on its own
  pins only, while the head's supply is on. There is no live picture while printing: a frame's conversion costs most of a
  line's 28 ms, and the sensors' I2C is on the head's clock and data pins.
- **Saving** while the sensors capture has not been tried on the camera.
- **Battery**: plugged in, only the plug's mark shows: the reading then was 4802 mV on the camera, more than a lithium cell
  holds, and is not understood yet. The reading follows the SDK's code for a sister board; the levels are stock's. Which bit says that power comes
  from outside is inferred. **Clock**: kept by the power chip as stock does it; it was read on the camera (2026-12-24, never set: 13 June 2000, so the count had been running for months, through power-offs);
  setting it from here has not been tried.
- **Power-off** does not run while a computer is connected. What stock does then is not established.
- The menus go to the screen on its tearing line (`Display::set_tear_free`), which the emulator cannot show: it does not model
  the panel's scan.

## Memory

Program and heap share the 4004 KB below the stack (`../apx/apx.ld`). The program is 2490 KB, most of it `apx`'s buffers,
ordinary variables: the screen's (307 KB), the two live pictures (230 KB), the 640 x 480 photo (450 KB), the printer's page
(192 KB), the codec's (576 KB). The heap has the rest, about 1514 KB: the second 640 x 480 picture (450 KB), the queue of
photos not yet written (576 KB), play back's picture (115 KB), the microphone's buffer (64 KB), the video recorder's buffers
while it records (132 KB) and, when the computer has asked for pictures of the screen, the debug link's copy of it (115 KB).
That is 1452 KB: **little is left**, and what makes the program larger comes out of it (a film did not start after a screen
picture, with the queue at 640 KB). The list's pictures are given back on leaving the page.

One photo, one page: nothing is allocated twice for capture, saving and printing. The live picture goes to the screen through
`present_live` with the status bar drawn into it, so it does not tear.

The launcher's kernel is above the stack, outside all this.

The program's own code is built for size (`Cargo.toml`), `apx` for speed: 342,486 bytes packed of the 344,064 there are in the flash (2026-12-26;
the library's own sort took 8.6 KB of it for two lists, hence `src/order.rs`), and 220 KB free below `0x02280000`; the live picture's longest waits are within 5 ms of the build for speed (emulator).

## Building and checking

`cargo build` here (or `cargo vpc build camera` in the repository's folder), then `./run_emu_checks.sh` (about a minute): twenty-one emulator sessions, and the printed page compared with what the
print head got. No flash driver is linked.

The menu and the settings have their own look (`src/theme.rs`): bright tiles on cream, with smooth drawings of our own
(`tools/gen_icons.py`, made into `src/icons.rs`). The other pages are dark blue.

The letters are DejaVu Sans ([LICENSE-DejaVu](LICENSE-DejaVu)), made into `src/font.rs` by `tools/gen_font.py`.
