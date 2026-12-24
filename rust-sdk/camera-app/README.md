# camera-app: the camera's own application, in Rust

The stock firmware's functions on `apx`. **Emulator only so far.** `build/camera.elf`, from the launcher or over USB
(`tools/ramlaunch.py rust-sdk/camera-app/build/camera.elf`).

| Where | Keys |
|---|---|
| Menu | UP, DOWN choose; SHUTTER opens |
| Photo | SHUTTER take a photo; PRINT printing on or off; M the other lens; BACK menu |
| Settings | UP, DOWN choose; SHUTTER opens a choice and confirms it; BACK or M goes back |
| Anywhere | POWER held two seconds: off. With the screen saver on, the next key only wakes the screen |

A photo is saved as `/PHOTO/PHOnnnnn.BMP` (640 x 480) and, with printing on, printed (as `apx` prints: greys, the heating it has
always used). Settings are kept in `/CAMERA.CFG`; without a card they last until the camera is off. The card is looked for at the start,
on changing page and when a photo is saved.

Not in yet: digital zoom, battery level, date and time, print mode and density, Video, Play back, formatting the card, USB disk and webcam.

## Memory

| Bank | What |
|---|---|
| EXTRA_RAM (768 KB) | code, `apx`'s screen buffers and the two live pictures |
| LOW_RAM `0x02080000` (512 KB) | the 640 x 480 photo (`apx`'s camera) |
| CODEC_RAM `0x022e0000` (1152 KB) | the printer's page (192 KB); the rest is kept for the picture codec's buffers |

One photo, one page: nothing is allocated twice for capture, saving and printing. The live picture goes to the screen through
`present_live` with the status bar drawn into it, so it does not tear.

## Building and checking

`make` (as `../devices`), then `./run_emu_checks.sh` (20 s): three emulator sessions, the printed page compared with what the print head
got, and the register checks of `../apx/tools` on this image. No flash driver is linked.

The letters are DejaVu Sans ([LICENSE-DejaVu](LICENSE-DejaVu)), made into `src/font.rs` by `tools/gen_font.py`.
