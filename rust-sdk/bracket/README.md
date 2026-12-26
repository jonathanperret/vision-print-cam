# bracket

The same scene at several exposures, saved raw on the card, to work out an HDR photo from. RAM image; the image sensors and the card only.

- `cargo vpc build bracket`: `build/bracket.elf`. `./run_emu_checks.sh`: a short run in the emulator (`HDR_SHOTS=.../B001`: with shots of the camera).
- What the program does and the files it writes: top of `src/main.rs`.
- `fuse.py FOLDER OUT` (numpy, pillow): each burst made into one picture, beside the automatic exposure. `--test`: a made-up scene.

## `Camera::take_hdr` and `apx/src/hdr.rs`

Three shots at different exposures merged into one photo; the method is at the top of `hdr.rs`. `take_hdr` takes the middle shot first, since that is the
exposure already in use, and keeps a frame when its brightness has changed and is steady. The shots take 0.5 to 0.9 s and the merge about 1.4 s; the scene and the camera should keep still.

What the exposure registers were measured to do, and how the merge was arrived at: [history](../../docs/history/bracket.md).
