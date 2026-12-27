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
So the wait went, and an animation covers the rest until the brightness is steady.
