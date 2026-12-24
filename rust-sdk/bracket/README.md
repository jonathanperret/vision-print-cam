# bracket

The same scene at several exposures, saved raw on the card, to work out an HDR photo from. RAM image; the image sensors and the card only.

- `make`: `build/bracket.elf`. `./run_emu_checks.sh`: a short run in the emulator.
- What the program does and the files it writes: top of `src/lib.rs`.
- `fuse.py FOLDER OUT` (numpy, pillow): each burst made into one picture, beside the automatic exposure. `--test`: a made-up scene.

State: ran in the emulator, whose pictures do not change with the exposure. Not yet on the camera: how many frames a change of exposure
takes, and whether putting the automatic white balance off keeps the colours or shifts them, are what its first run is to tell.
