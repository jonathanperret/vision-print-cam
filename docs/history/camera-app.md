# camera-app: history

Moved here from [its README](../../rust-sdk/camera-app/README.md) on 2026-12-26, as it was written. Not instructions.

HDR in this application: emulator only so far, whose pictures do not change with the exposure.

The page "Calibrate keys": in the emulator only so far;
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

Keeping `APPS/autostart.elf` from starting (`camtest.py stay`): the call-off itself ran on the camera,
10 times out of 10, with the application in the RAM, 2026-12-25; it is asked for before the camera becomes a disk, or the computer sees it too late.

## Where `rust-sdk/camera-app/README.md` spoke of the C SDK

The lines as they were until 2026-12-26:

- holds, and is not understood yet. The reading follows the SDK's code for a sister board; the levels are stock's. Which bit says that power comes

## The start of a lens (2026-12-27)

The page said "Starting..." for 0.8 s and more, half of it the stock firmware's wait of 400 ms before the capture. Measured on the camera (build `ceae34067b65ed3b`, a program for this
alone, not kept): waits of 400, 200, 100, 50, 20 and 0 ms, both lenses, twice, the second time in the reverse order. No capture error in the 24 starts. Times from the start's beginning to the first good picture:

| | 400 ms | 0 ms |
|---|---|---|
| Good light (front lens, second round) | 849 ms | 487 ms |
| Dim (selfie lens): brightness steady | 1110 ms | 1110 ms |

In the dim case the first pictures are nearly black (brightness 1 of 255, then 9, 15, 28) and the wait only hid some of them. In the first round the front lens saw nothing (brightness 0 to 2) until it was turned to the light.
So the wait went. An animation covered the rest until the brightness was steady; the owner then asked why wait for the exposure at all, and it opens on the first picture.

Later the same night, in a dark room, each with both lenses (programs not kept):

- Waits at 100, 50, 20, 10, 4 and 0 % (build `7530ae58a578d670`, two rounds): the start took 340, 234, 170, 149 and 137 ms; at 0 % the sensor did not answer. The fitted sensor is asked for first now; the three others cost 20 ms each.
- The gain given back after the start (build `3ae4669baeb1862d`): overwritten, in every order tried, also with the automatic exposure off.
- A lens woken without its register table (build `8d11e3d46b146035`): 0 pictures in 8 starts out of 8.
- The longest exposure held at 30 ms at first (same build): the highest gain 335 to 402 ms after the start's beginning, in place of about 900.

The diaphragm closed in 180 ms and opened in 240 at first (build `628053d516467f15`): a switch showed the new lens after 425 to 484 ms. In 90 and 120 ms (build `e2da61cea587381d`):
after 368 ms, with 4 pictures to close and 2 to open. The owner tried both in the hand and kept the second.

## The torch, and the zoom of films (2026-12-27)

Asked by the owner, who then asked what else of the stock firmware was missing. Seen by running the stock firmware in the emulator: POWER pressed short is the torch on its Photo and Video pages; it stays
lit through a lens change, a shot and a film and goes out with the page. Also there and not here: photo frames (a short UP or DOWN on the Photo page), a Music page (MP3), four games.
The owner found the exposure on the Video page of little use: the stock firmware's zoom took its keys.

On the camera, build `24a4f821bee9d029`, from RAM, driven from the computer, the lens against a fabric: the torch lights and goes out with the page and during a film; at 1.8 and 4.0 the picture is the middle of the one at 1.0,
within 2 dots of the screen (correlation 0.997 and 0.992). A film zoomed to 4.0 and back: 204 pictures in 12.6 s, the longest wait 96 ms; one without the zoom, in the dark: 67 in 5.4 s, 101 ms.

The exposure control went from the Webcam page too (owner); `apx::exposure` stays, used by `rust-sdk/devices`. Photo frames: the owner does not want them.

The Webcam page then got the zoom too, and both pages the reticle (owner). On the camera, build `27d66c22aec434db`, recorded by a Mac (ffmpeg): pictures at 640 x 480 and at 320 x 240, zoomed in both,
130 and 160 of them in 8 s; build `ac729586b227e243`: the reticle on the Webcam page, up to 4.0. First recorded run of that page on the camera; its sound was not looked at.

## Webcam and disk at once (2026-12-27, issue 8)

One USB device with both, so that the owner has nothing to choose before plugging in. The former C SDK had done it on a sister camera. The owner agreed to: the Webcam page opening by itself, a print or a film finished first, the page kept in the menu,
and the webcam also beside the disk the computer can write.

Prototype on the camera with a Mac: disk alone 3.1 MB/s; 640 x 480 at 16 to 20 pictures a second, 14 to 18 with the disk read at 2.0 MB/s; 320 x 240 at 20 with 2.3 MB/s; every byte the same, no picture damaged. macOS does not open the video when the camera is
plugged in or listed; the first picture comes 0.33 s after a program opens it. The gaps of 0.4 to 0.7 s in the sound are also in the plain webcam example (issue 9).

**The card's writes moved out of the USB driver** to the program's loop (owner's idea). 10 MB written by the Mac while it films:

| Writes | Longest wait between two pictures | Written | Written, nobody filming |
|---|---|---|---|
| in the driver (build `8370c3e74fe4b642`) | 346 ms | 2.44 MB/s | 3.01 MB/s |
| in the loop (build `6adf07ba1e3b75b2`) | 84 ms | 1.48 MB/s | 2.36 MB/s |

**macOS never says that the disk is ejected**: a disk that once refused to be locked in is one ejected by hand to it for good (`fKnownManualEject`, Apple's IOSCSIBlockCommandsDevice.cpp), and ours refuses while it is read-only. So the page asks to eject, then
BACK; the tools send the camera a request of their own (`give-back` in `camtest.py`, used by `camput.py`).

Build `f7b19c6c420a28b9`: `camput.py` during a recording of 30 s, which went on when the card was given back (373 pictures, none damaged, longest wait 156 ms). Opened by the Mac during a film: the film went on, and the pictures started 0.2 s after it was stopped (115 in 8 s), then back to the Video page. Not tried: Linux, Windows; opening during a print.

**The eject, repaired** (2026-12-28): that macOS no longer said so was a regression, which the owner pointed out: before, the page's disk joined the bus afresh. It does again: the camera, webcam included, leaves the bus and comes back with
the card writable, and lets it be locked in. After an eject it stays on the bus; after BACK alone it leaves once more. The emulator's computer had always sent the eject command, which hid this; it now does as macOS.
On the camera with a Mac (2026-12-29, build `472bdf0ea67302df`, from RAM): writable 2.5 s after the page was opened; three ejects out of three by `diskutil eject` closed the page, and the read-only disk was back some 5 s later with the file written.
The third while ffmpeg recorded: the video went on on the Webcam page after 0.8 s without a picture (153 in 14 s, none damaged). Not tried: BACK without an eject.

## The New Year theme (2026-12-29)

Asked by the owner for New Year's Eve: menus, frame, printed footer and countdown, all four, as a setting. The earlier "no photo frames" stands otherwise.

- **The camera restarted at every photo with printing on** (build `e03807de42054049`): the footer shrank the photo a pixel at a time through `Page::get` and `Page::set`, with no
  `service()` since the shutter, and the watchdog's time ran out before the photo was saved. The same build with nothing but the watchdog fed between the steps printed. The emulator, faster there, passed it. The log's
  times hid it: the tick counter loses half a second when nothing reads it for that long. The starter, which runs after a reset, leaves no crash record to read, and the RAM did not keep marks through the reset.
  Now by slices, with `service()` between: a reprint from Play back with the footer went to its end on the camera (build `4ad8fbd70ae94cc8`, 512 lines).
- **HDR ran out of memory** in the emulator, with the theme's 20 KB more of program: the heap had about 27 KB to spare on main at the merge. The merge now needs 38 KB less, its photo the same bytes.
- **On the camera**, build `b55f940fe3d966df`, from RAM: a photo taken with printing on was saved and printed to its end (512 lines, 15.9 s of supply). Then installed in the flash. Not tried there: HDR with the theme,
  the countdown and its tune (emulator only).
- **The Photo page was sluggish** (owner). Measured on the camera, in a dim room, 80 ms of exposure:

  | Live picture | Drawing on it | Pictures a second |
  |---|---|---|
  | with the frame, a dot at a time | 81 ms | 8.2 |
  | without the frame | 6 ms | 12.4, the sensor's own |
  | with the frame, by rows | 33 ms | 12.4; 10 under the last ten seconds' digits |

  With the exposure held to 60 ms, as Video does: 16.4 without the frame. The frame is now worked out once, as runs of one colour, and copied into each picture; its time on the camera was not measured. Kept in memory during an HDR photo it
  left no piece large enough for the merge (panic in the emulator): it is let go before, and made again after. The screen's two hardware overlays are not used.
- The countdown, its digits, the wish and the fireworks were seen on the camera's screen with a clock made to say 23:59:40, the frame drawn by rows. Its tune ran, but nobody said they heard it.
- **Build `634d8a3342f1f005` does not film once the Photo page has been open with the theme on** ("Memory", "Erreur de caméra"; emulator). It was installed so: the emulator's log of a film after two HDR photos said it, and
  was not read to its end; GitHub's checks found it on the next build. A film needs 132 KB in one piece. The frame was made before the camera takes its second picture's 450 KB, so that letting it go left a hole of 63 KB in the middle. It is
  now made after, and let go on leaving the page; and the photos' queue has 512 KB in place of 576 (about twelve photos, not thirteen), since main's own 6 KB more were enough to stop films without the theme too.
  Session `festive` of the checks: two HDR photos with the theme, then a film.
  On the camera, build `dc9a14714a210133` from RAM, theme on: a photo, an HDR photo (merged in 1.7 s) and a film of 4 s, one after the other. Then installed in the flash.
