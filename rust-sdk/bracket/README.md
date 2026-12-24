# bracket

The same scene at several exposures, saved raw on the card, to work out an HDR photo from. RAM image; the image sensors and the card only.

- `make`: `build/bracket.elf`. `./run_emu_checks.sh`: a short run in the emulator.
- What the program does and the files it writes: top of `src/lib.rs`.
- `fuse.py FOLDER OUT` (numpy, pillow): each burst made into one picture, beside the automatic exposure. `--test`: a made-up scene.

## On the camera (2026-12-24, build `95a2bd4ef945e0a2`, a window seen from inside, overcast; two bursts, nothing moving)

- Fixed exposures work. The automatic exposure used 151 lines (10 ms); the shots were 604, 151 and 37 lines (40, 10 and 2.5 ms), read back the same.
- A new exposure shows in the frame that ends about 100 ms after it is sent (97 to 107 ms); of 5 changes that were followed for 1.2 s, two
  had one frame of a value in between, and all were steady from 140 ms on. Not known: whether the second write, at 100 ms, is needed.
- Frames come every 33 ms, 40 ms at 604 lines. The three shots took 793 ms, with the program waiting at least 200 ms for each.
- A fixed exposure of the automatic one's lines gives the same brightness (113): the gain does not change with the switch.
- Mean brightness 195, 113, 43; nearly white pixels (above 247) 30.7, 12.0, 0.0 %; the fusion 0.2 %, and no nearly black ones.
- White balance: left on, U and V move by at most 5 of 255 after a change, over about a second. Off, they jump once by up to 4 in the study, and the
  burst with it off drifts as much as the other: no reason to switch it off.
- `fuse.py` as it is brings back the sky and the window frame together. It leaves a light halo along strong edges, and the sky is rather flat.

The program was launched as a copy made by `tools/bootmarks.py clean` (branch `check/camtest`); not tried without it.
