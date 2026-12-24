# The launcher

Lists the `.APX` programs in the memory card's `APPS` folder and starts the chosen one. `build/LAUNCHER.APX`; it replaces the SDK's C
example `sd-boot` for every use but the flash hook (`../../sdboot/README.md`), which needs an image that can start cold.

UP and DOWN choose (held: go on), SHUTTER or M starts, BACK reads the card again, POWER held three seconds turns the camera off.
`APPS/AUTOBOOT.TXT` naming a file starts it after three seconds unless a key is pressed. The card is only read.

- **From the card alone**: `../../re/video/MOV00001.AVI` holds it. Copy that to `VIDEO/MOV00001.AVI`, the programs to `APPS/`, then play
  the clip in the camera's Play Back page. Made by `python3 re/video/mkcodelaunch.py OUT.avi rust-sdk/launcher/build/LAUNCHER.APX --on-play`.
- **Over USB**: `tools/ramlaunch.py rust-sdk/launcher/build/LAUNCHER.APX`.

Ran on the camera from the clip (owner, 2026-12-24). In the emulator: each of the seven programs in Git started from the list, one through `AUTOBOOT.TXT`, one from the clip.
30 frames per second while the list moves, 23 ms of work each, 14 of them the conversion of the picture. The log (`tools/apxd.py logs`) gives
the same figures on the camera. The file headers are checked after the list is on the screen, one at a time.

Memory: only the windows a clip can carry (`launcher.ld`). The SDK's loader must set aside what a new program puts over this one, at most
504 KB, so the screen buffers are left out of what it protects; with them `DOOM.APX` is refused.

The letters are Aileron Regular (CC0, from Pillow), made into `src/font.rs` by `tools/gen_font.py`.
