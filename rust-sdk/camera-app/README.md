# camera-app: the camera's own application, in Rust

The stock firmware's functions on `apx`. The first version of the Photo page ran on the camera (2026-12-24: both lenses,
two photos saved, one print); **what came after it is emulator only**. `build/camera.elf`, from the launcher or over USB
(`tools/ramlaunch.py rust-sdk/camera-app/build/camera.elf`).

| Where | Keys |
|---|---|
| Menu | UP, DOWN choose; SHUTTER opens. With a computer on USB there is also the card as a disk |
| Printing | BACK or POWER stops the print (the paper is still fed out) |
| Photo | SHUTTER take a photo; PRINT printing on or off; M the other lens; UP, DOWN zoom (hold for more); BACK menu |
| Settings | UP, DOWN choose; SHUTTER opens a choice and confirms it; BACK or M goes back |
| Anywhere | UP and DOWN held repeat (`apx::Repeat`): zoom, lists, date fields |
| Anywhere | POWER held two seconds: back to the card launcher if it started the program, else off. With the screen saver on, the next key only wakes the screen |

The Photo page has the sensor give 640 x 480 pictures all the time (`Camera::poll_zoomed`), and SHUTTER takes the one on the
screen (`Camera::shoot`): a white frame says so, and the live picture goes on. The photo is encoded at once
(`/PHOTO/PHOnnnnn.JPG`, `apx::jpeg`, quality 90, with the date in Exif if the clock is set), then its file is made, opened and
written 4 KB at a time, one step at each turn of the main loop; a second shot waits or is refused, and whatever needs the card,
the camera or the power waits for the file. The log names a card step over 30 ms, and gives the longest wait between two live
pictures around each shot (one frame in the emulator, about 0.26 s for a zoomed photo, which is enlarged by computation). With
printing on, the file is written first, then the print starts: the photo shows dimmed, with BACK's picture and a stop sign
above it, and is uncovered as the paper comes out; a picture of the paper being torn off follows. Nothing on the screen names a
key in words: its symbol is shown (`apx::keyicon`; `ui::text` takes its markers).
Settings are kept in `/CAMERA.CFG`; without a card they last until the camera is off. The card is looked for at the start, on
changing page and when a photo is saved.

Not in yet: Video, Play back, formatting the card, the webcam.

## What differs from stock, and what is not certain

- **Zoom** runs from 1.0 to 4.0 in tenths. The live picture is made from the middle of the sensor's
  640 x 480 by the CPU, and the photo is that middle enlarged (bilinear, in quarters of a pixel). Stock shows up to 8.0X, with a
  bar and brackets; we stop where there is still something to see, and show four corners moving out as the zoom grows.
- **Density** starts at Normal. At High (stock's default) a very dark picture needs about 18.2 s of head supply, as in stock,
  and `apx` stops at 18 s: the print would end early with a printer error.
- **Printing** takes 13 to 16 s. Between two lines, with the strobe low, `apx` calls a function of the program's
  (`Printer::print_with`): it reads the keys and uncovers a few columns of the photo, about 1 ms, and is told not to draw
  when the job is heading past 17 s. Pulses and their lengths are unchanged. The screen driver therefore writes while the
  head's supply is on, which the register checks otherwise forbid; `tools/check.py` allows it for this program (its own pins
  only, as `tools/sdk_writes.txt` lists them). There is no live picture while printing: a frame's conversion costs most of a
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

| Bank | What |
|---|---|
| EXTRA_RAM (768 KB) | code, `apx`'s large screen buffer and the two live pictures (the card driver and FatFs went to RUNTIME and the screen's small buffer to LOW_RAM, to make room) |
| LOW_RAM `0x02080000` (1024 KB) | the two 640 x 480 pictures the sensor fills in turn, one of them the photo; the screen's small buffer (77 KB) |
| CODEC_RAM `0x022e0000` (1096 KB) | the printer's page (192 KB), the codec's buffers (690 KB) |

One photo, one page: nothing is allocated twice for capture, saving and printing. The live picture goes to the screen through
`present_live` with the status bar drawn into it, so it does not tear.

## Building and checking

`make` (as `../devices`), then `./run_emu_checks.sh` (20 s): eight emulator sessions, the printed page compared with what the
print head got, and the register checks of `../apx/tools` on this image. No flash driver is linked.

The letters are DejaVu Sans ([LICENSE-DejaVu](LICENSE-DejaVu)), made into `src/font.rs` by `tools/gen_font.py`.
