# camera-app: the camera's own application, in Rust

The stock firmware's functions on `apx`. `build/camera.elf`, from the launcher or over USB
(`tools/ramlaunch.py rust-sdk/camera-app/build/camera.elf`).

| Where | Keys |
|---|---|
| Menu | UP, DOWN choose; SHUTTER opens. The last tile, Computer, can be chosen with a computer on USB: it leads to the card as a disk and the webcam |
| Webcam | M the other lens; UP, DOWN the longest exposure; BACK menu |
| Printing | BACK or POWER stops the print (the paper is still fed out) |
| Video | SHUTTER start and stop (BACK stops too); M the other lens; UP, DOWN the longest exposure; BACK menu |
| Photo | SHUTTER take a photo; PRINT printing on or off; M the other lens; UP, DOWN zoom (hold for more); BACK menu |
| Settings | UP, DOWN choose; SHUTTER opens a choice and confirms it; BACK or M goes back |
| Anywhere | UP and DOWN held repeat (`apx::Repeat`): zoom, lists, date fields |
| Anywhere | POWER held three seconds (a gauge fills up on the screen): back to the card launcher if it started the program, else off. With the screen saver on, the next key only wakes the screen |

The Photo page has the sensor give 640 x 480 pictures all the time (`Camera::poll_zoomed`), and SHUTTER takes the one on the
screen (`Camera::shoot`): a white frame says so, and the live picture goes on. Each press takes a photo: it is encoded at once
(`apx::jpeg`, quality 90, with the date of that moment in Exif if the clock is set) into a queue in RAM (640 KB on the heap:
10 photos of 64 KB, about 15 as they mostly are), and the queue is written to `/PHOTO/PHOnnnnn.JPG` in the order of the
presses, 4 KB at a time between live pictures. The status bar shows how many are left. A press is refused only when the queue is
full. Before a print, play back, the USB disk and power-off, the queue is written out; if the card fails, the screen says how
many photos were lost. The log names a card step over 30 ms, and gives the longest wait between two live pictures around each
shot (a zoomed photo takes longer: it is enlarged by computation). With
printing on, the file is written first, then the print starts: the photo shows dimmed, with BACK's picture and a stop sign
above it, and is uncovered as the paper comes out; a picture of the paper being torn off follows. Nothing on the screen names a
key in words: its symbol is shown (`apx::keyicon`; `ui::text` takes its markers).
Settings are kept in `/CAMERA.CFG`; without a card they last until the camera is off. The card is looked for at the start, on
changing page and when a photo is saved.

**Video** films 640 x 480 with sound into `/VIDEO/MOVnnnnn.AVI` (`apx::avi`, `apx::mic`); while it records, the program does
nothing else. UP and DOWN choose the longest exposure (`apx::exposure`). With "loop recording" at 1, 5 or 10 minutes the film
goes on in pieces, and when the card is full the oldest film is deleted.

**Play back** shows the card's photos and films, the newest first (any JPEG in `/PHOTO` and AVI in `/VIDEO`; our photos and
films share their numbers, which give the order, as the card's files have no dates): DOWN older, UP newer, PRINT prints a photo,
SHUTTER plays a film (SHUTTER pauses, BACK stops; UP forward and DOWN back, 5 s a press,
and held they run through it, silently, faster and faster), M deletes after asking, BACK leaves.

**Webcam** is `apx::webcam`, the camera and microphone for the computer, with the live picture on the screen too and a red dot
while pictures arrive there. It borrows the photo queue's memory (written out first). Leaving the page, or unplugging, goes back
to the menu.

**The log** has the time since the start on each line, and is also kept on the card, `/CAMERA.LOG`, so that it can be read
on a computer after the fact: what is new is added a few seconds after the last key, after a print that failed, and before
power-off; never during a print or a recording. At 64 KB it becomes `/CAMERA.OLD` and a new one starts.

**A print** is asked of the driver first (a feed of no line: pins, camera stopped, paper, temperature; nothing heats or moves),
and only then does the screen show it. A failure says why, with a short code: `PIN` a printer pin not as it should be, `CAM`
the sensors still writing, `LCD` the screen's transfer stuck, `THM` the head's temperature not read, `18S` stopped after 18 s,
`STB` the strobe or supply, `INIT` no printer at the start.

**Settings** ends with "format card" (asked first, Cancel chosen): FAT or FAT32 by the card's size, the settings written back.

## On the camera

2026-12-24, build `fc8f41c8abb83cb6`, driven from the computer (`tools/camtest.py`): `tests/tour.cam` passed whole (54 steps:
photo, zoom, a 10 s film played back, a print of 512 lines with no refused temperature reading), and in a film DOWN held to
the start, pause then UP, resume and UP held to the end. Each resume started with a whole block of sound, with no underrun.
The computer showed one disk after two refreshes. The film: 204 frames in 10.2 s, the longest wait between two pictures
499 ms and the longest card write 364 ms.

Not recorded as run on the camera: formatting, this program's webcam page, setting the clock.

**The noise on resume** (a short hiss, heard by the owner with earlier builds, the last `b742d484d92090d9`): not settled. A
microphone beside the camera caught no clear hiss that day, neither with this build nor with the one that had hissed, so it
is still to be heard by ear. The cause is a **hypothesis**: the next block of sound was queued right after a shortened first
one was started, the DMA took its length for the first block's, and read past the end. Resume now starts with a whole block
and queues the next once the DMA is seen running.

## Games: not built

The menu keeps a place for a "Jeux" tile. What exists: the launcher's kernel stays at `0x023f2000` while a program runs, can
load any program of the card, and on POWER held loads `APPS/launcher.elf`, which must hold the same kernel. This application
uses nothing from `0x023f2000` up, so the kernel can stay resident beside it as beside any program. Three ways, for the owner
to choose:

1. **The tile goes to the launcher** (`apx::exit()`): a few lines. The games are the launcher's list, in the launcher's look;
   leaving a game comes back to that list, and from there one picks the camera again. Needs the application to have been
   started by the launcher (else the tile is left out).
2. **The application's own list, and back to it after a game**: the application lists `/APPS` itself (names only, in this
   look) and asks the kernel to start one and to load `APPS/camera.elf` afterwards: "start this file, come back to that one".
   The kernel checks and loads as now; a damaged file brings the application back with a message. The kernel has 368 bytes
   free of its 24 KB, so it grows into the 32 KB stack above it (its start stays). Programs built since they can go back
   still can, as they only call the return address. Recommended.
3. **The application is the launcher** (`APPS/launcher.elf`, with the kernel in its file and the list code): games come back to
   it with no new request to the kernel, but one build must hold both, the same-build rule then ties the camera to the kernel,
   and the video clip that starts all this would have to hold a program several times larger.

The list code need not be shared in ways 1 and 2: the launcher's is tied to its drawing and to the kernel's calls, and a list
of names from `apx::card` is short.

## What differs from stock, and what is not certain

- **Zoom** runs from 1.0 to 4.0 in tenths. The live picture is made from the middle of the sensor's
  640 x 480 by the CPU, and the photo is that middle enlarged (bilinear, in quarters of a pixel). Stock shows up to 8.0X, with a
  bar and brackets; we stop where there is still something to see, and show four corners moving out as the zoom grows.
- **Density** starts at Normal. At High (stock's default) a very dark picture needs about 18.2 s of head supply, as in stock,
  and `apx` stops at 18 s: the print would end early with a printer error.
- **Printing** takes 13 to 16 s. Between two lines, with the strobe low, `apx` calls a function of the program's
  (`Printer::print_with`): it reads the keys and uncovers a few columns of the photo, about 1 ms, and is told not to draw
  when the job is heading past 17 s. Pulses and their lengths are unchanged. The screen driver therefore writes, on its own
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

Program and heap share the 4004 KB below the stack (`../apx/apx.ld`). The program is 2353 KB, most of it `apx`'s buffers,
ordinary variables: the screen's (307 KB), the two live pictures (230 KB), the 640 x 480 photo (450 KB), the printer's page
(192 KB), the codec's (576 KB). The heap has the rest, about 1650 KB: the second 640 x 480 picture (450 KB), the queue of
photos not yet written (640 KB), play back's picture (115 KB), the microphone's buffer (64 KB), and the video recorder's
buffers while it records (132 KB): 1401 KB in all.

One photo, one page: nothing is allocated twice for capture, saving and printing. The live picture goes to the screen through
`present_live` with the status bar drawn into it, so it does not tear.

## Building and checking

`cargo build` here (or `cargo vpc build camera` in the repository's folder), then `./run_emu_checks.sh` (about a minute): sixteen emulator sessions, and the printed page compared with what the
print head got. No flash driver is linked.

The menu and the settings have their own look (`src/theme.rs`): bright tiles on cream, with smooth drawings of our own
(`tools/gen_icons.py`, made into `src/icons.rs`). The other pages are dark blue.

The letters are DejaVu Sans ([LICENSE-DejaVu](LICENSE-DejaVu)), made into `src/font.rs` by `tools/gen_font.py`.
