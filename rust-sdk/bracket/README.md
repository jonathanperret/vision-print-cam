# bracket

The same scene at several exposures, saved raw on the card, to work out an HDR photo from. RAM image; the image sensors and the card only.

- `cargo vpc build bracket`: `build/bracket.elf`. `./run_emu_checks.sh`: a short run in the emulator (`HDR_SHOTS=.../B001`: with shots of the camera).
- What the program does and the files it writes: top of `src/main.rs`.
- `fuse.py FOLDER OUT` (numpy, pillow): each burst made into one picture, beside the automatic exposure. `--test`: a made-up scene.

## On the camera (2026-12-24, build `95a2bd4ef945e0a2`, a window seen from inside, overcast; two bursts, nothing moving)

- Fixed exposures work. The automatic exposure used 151 lines (10 ms); the shots were 604, 151 and 37 lines (40, 10 and 2.5 ms), read back the same.
- From one fixed exposure to another, the new one shows in the frame that ends 78 to 107 ms after it is sent, sometimes after one frame of a
  value in between; steady from 140 ms on. From the automatic exposure it took 204 ms in both bursts: the first write is lost (the
  automatic exposure's last update comes after it, it seems) and the second, at 100 ms, is the one that counts.
- Frames come every 33 ms, 40 ms at 604 lines. The three shots took 793 ms, with the program waiting at least 200 ms for each.
- A fixed exposure of the automatic one's lines gives the same brightness (113): the gain does not change with the switch.
- Mean brightness 195, 113, 43; nearly white pixels (above 247) 30.7, 12.0, 0.0 %; the fusion 0.2 %, and no nearly black ones.
- White balance: left on, U and V move by at most 5 of 255 after a change, over about a second. Off, they jump once by up to 4 in the study, and the
  burst with it off drifts as much as the other: no reason to switch it off.
- `fuse.py` (exposure fusion) brings back the sky and the window frame together, with a light rim in the sky along the window frame: 57 of 255
  brighter there than further in, while the darkest shot is even.

## `Camera::take_hdr` and `apx/src/hdr.rs`

The merge that came out of this (the method is at the top of `hdr.rs`): the same rim is 12, and white things stay white. Tried and left: mixing
the shots by weights that follow the edges (no rim, but grey and flat). `take_hdr` takes the middle shot first, since that is the exposure already in
use, and keeps a frame when its brightness has changed and is steady. On the computer and in the emulator the result is the same byte for byte, from
the camera's shots too; the merge takes 1.4 s in the emulator.

On the camera (2026-12-24, build `ae81b63f02e92a0c`), three photos by the owner, camera in hand: a window twice, a room with a lamp. Bright and dark both
show, no double edges seen. The shots took 0.52, 0.94 and 0.53 s, the merge 1.4 to 1.5 s; the shots were moved by up to 9 pixels. The slow one (automatic exposure
453 lines, so that the middle shot had to change it too) waited 13 frames for its middle shot for want of a brightness to compare with; since changed
to compare with its first frame: in a dim room (automatic exposure 1208 lines) the shots then took 0.68 to 0.76 s (2026-12-25).

The program was launched as a copy made by `tools/bootmarks.py clean`; not tried without it. All of the above ran on the C SDK's drivers (up to commit
`f8d1a28`); on the Rust drivers, in the emulator only: same results.

On the Rust drivers, in the camera application (`rust-sdk/camera-app`, 2026-12-25 and 26, from RAM, keys pressed over USB): six HDR photos, HDR
switched on and off with M held. In a dim room of little contrast they came out darker than an ordinary photo (mean 93 against 127, build
`8dd4e0bd94d8d24e`): no shot can be longer than the automatic exposure there, and the brightness was spread upwards only. Since corrected (`NARROW` in
`hdr.rs`), build `174f03b3199f5e2f`: 155 against 138, on the screen's copy of the photos. A room at night with lit lamps: the shape of a lamp shade shows
where it was a white patch, the dark parts are greyer, the picture as a whole is a little darker (97 against 110) and flatter. Not printed on the camera yet.
