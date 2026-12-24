# The launcher

Lists the `.APX` programs in the memory card's `APPS` folder and starts the chosen one. `build/LAUNCHER.APX`. It replaces the SDK's C
example `sd-boot`.

UP and DOWN choose (held: go on), SHUTTER or M starts, BACK reads the card again, POWER held three seconds turns the camera off.
`APPS/AUTOBOOT.TXT` naming a file starts it after three seconds unless a key is pressed. The card is only read.

- **From the card alone**: `../../re/video/MOV00001.AVI` holds it. Copy that to `VIDEO/MOV00001.AVI`, the programs to `APPS/`, then play
  the clip in the camera's Play Back page. Made by `python3 re/video/mkcodelaunch.py OUT.avi rust-sdk/launcher/build/LAUNCHER.APX --on-play`.
- **Over USB**: `tools/ramlaunch.py rust-sdk/launcher/build/LAUNCHER.APX`.

Ran on the camera from the clip (owner, 2026-12-24), before it was moved to the top of the RAM; since then in the emulator only. There: each of the seven programs in Git started from the list, one through `AUTOBOOT.TXT`, one from the clip.
30 frames per second while the list moves, 23 ms of work each, 14 of them the conversion of the picture. The log (`tools/apxd.py logs`) gives
the same figures on the camera. The file headers are checked after the list is on the screen, one at a time.

Memory (`launcher.ld`): one block at the top of the RAM, from `0x02358000` to the end, so that a program is read from the card straight to its
place while the launcher is still running. The first 239 KB are in `LAUNCHER.APX`; the heap, the screen buffers and the stack follow, and
are not. None of our programs has data above `0x02358000`. If one did, that part would be kept aside while the rest is read (`apx_app_launch`,
in `appotech-sdk/src/app_launch.c`), with room for 504 KB.

The letters are Aileron Regular (CC0, from Pillow), made into `src/font.rs` by `tools/gen_font.py`.

## The programs

Each program's `make` also makes its `.APX` file: `HELLO` (`example`), `DEMO`, `PREVIEWR` (`preview-rs`), `KEYS` (`keymeasure`), `DEVICES`,
`PD1000`, `DRIVE` and `WINDUP` in their `build/` folders, and `DOOM` in `doom/image/` (it holds the game data). All but `PREVIEWR` are in Git.

## Starting at power-on (removed)

A hook in the flash that started the C launcher from the card at power-on, or else the stock firmware, was built and tried in the emulator
only. It is in Git up to commit `08c640c`, in `sdboot/` (`README.md`: the design, the free flash space, the recovery). It needs a launcher
that can start cold, which this one cannot. The SD driver's pins and the stock firmware's own updater are described in
`re/sd-pins.md` and `re/stock-updater.md`.
