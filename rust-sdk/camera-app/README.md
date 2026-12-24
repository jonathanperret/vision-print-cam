# camera-app: the camera's own application, in Rust

The stock firmware's functions on `apx`. The first version of the Photo page ran on the camera (2026-12-24: both lenses,
two photos saved, one print); **what came after it is emulator only**. `build/camera.elf`, from the launcher or over USB
(`tools/ramlaunch.py rust-sdk/camera-app/build/camera.elf`).

| Where | Keys |
|---|---|
| Menu | UP, DOWN choose; SHUTTER opens |
| Photo | SHUTTER take a photo; PRINT printing on or off; M the other lens; UP, DOWN zoom (hold for more); BACK menu |
| Settings | UP, DOWN choose; SHUTTER opens a choice and confirms it; BACK or M goes back |
| Anywhere | UP and DOWN held repeat (`apx::Repeat`): zoom, lists, date fields |
| Anywhere | POWER held two seconds: off. With the screen saver on, the next key only wakes the screen |

A photo is saved as `/PHOTO/PHOnnnnn.BMP` (640 x 480) and, with printing on, printed. Settings are kept in `/CAMERA.CFG`;
without a card they last until the camera is off. The card is looked for at the start, on changing page and when a photo is saved.

Not in yet: Video, Play back, formatting the card, USB disk and webcam.

## What differs from stock, and what is not certain

- **Zoom** runs from 1.0 to 4.0 in tenths. Up to 2.0 the capture's scaler takes a smaller part of the sensor's picture; beyond,
  the live picture is enlarged from that part by the CPU (about 20 ms a picture), and the photo likewise from its centre. Stock
  shows up to 8.0X, with a bar and brackets; we stop where there is still something to see.
- **Density** starts at Normal. At High (stock's default) a very dark picture needs about 18.2 s of head supply, as in stock,
  and `apx` stops at 18 s: the print would end early with a printer error.
- **Battery**: the reading follows the SDK's code for a sister board; the levels are stock's. Which bit says that power comes
  from outside is inferred. **Clock**: kept by the power chip as stock does it; it was read on the camera (2026-12-24, never set: 13 June 2000, so the count had been running for months, through power-offs);
  setting it from here has not been tried.
- **Power-off** does not run while a computer is connected. What stock does then is not established.
- The menus go to the screen on its tearing line (`Display::set_tear_free`), which the emulator cannot show: it does not model
  the panel's scan.

## Memory

| Bank | What |
|---|---|
| EXTRA_RAM (768 KB) | code, `apx`'s screen buffers and the two live pictures (the card driver and FatFs went to RUNTIME to make room) |
| LOW_RAM `0x02080000` (512 KB) | the 640 x 480 photo (`apx`'s camera) |
| CODEC_RAM `0x022e0000` (1152 KB) | the printer's page (192 KB); the rest is kept for the picture codec's buffers |

One photo, one page: nothing is allocated twice for capture, saving and printing. The live picture goes to the screen through
`present_live` with the status bar drawn into it, so it does not tear.

## Building and checking

`make` (as `../devices`), then `./run_emu_checks.sh` (20 s): five emulator sessions, the printed page compared with what the
print head got, and the register checks of `../apx/tools` on this image. No flash driver is linked.

The letters are DejaVu Sans ([LICENSE-DejaVu](LICENSE-DejaVu)), made into `src/font.rs` by `tools/gen_font.py`.
