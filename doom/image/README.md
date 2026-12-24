# The DOOM image

`doom.elf`, for `/APPS` on a memory card, `tools/ramlaunch.py`, the emulator and its web page. Its source is our fork of the DOOM port,
[Action_Digital_Kids_Camera_DOOM at commit `7b8d6c1`](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/7b8d6c1d38415bf8acc9ae6aa9b88f4eb9837c5c) (GPL v2, see its LICENSE),
built with [`appotech-sdk` at commit `c7cf282`](https://github.com/jonathanperret/appotech-sdk/tree/c7cf28290fe3c187b5fe88e49c90e48ccd6cc406) and written by this repository's
[tools/program_file.py](../../tools/program_file.py) and [Makefile](Makefile); build `05578cd3ff693a5e`. The page's workflow does not build it, so the image is kept here.

To rebuild it, from the top folder:

```sh
make -C doom/image                                                # downloads the fork at that commit into doom/image/build/
make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM   # or uses your own copy as it is
```

It needs the C toolchain and TinyUSB in `appotech-sdk`, and Python with `pyelftools` (see the main README). After a change in the fork, push
it, then put the new commit in the [Makefile](Makefile) and the commit and build ID here. The build date is in the image, so two builds of
the same source differ by a few bytes.

It reads several keys at once (2026-12-24; the combinations tried on the camera all work, owner): UP, SHUTTER or both, each with BACK or M, so walking, turning and firing go
together; SHUTTER with DOWN; and DOWN, BACK, M and PRINT two at a time. Not told: PRINT or DOWN beside UP, PRINT beside SHUTTER (the first key counts), anything
beside POWER. UP + SHUTTER + BACK or M rests on computed values, 4 counts apart, not measured ones, and works on the camera ([re/keys](../../re/keys/README.md)). The
decoder is `firmware/port/ladder_vision211646.h` in the fork.

POWER held shows a gauge from 0.65 s, when the menu opens, to 3 s, when DOOM ends (2026-12-24; ran on the camera, POWER pressed over USB). The build before, `aac05033b052d508`, had none.

The build before that, `41fc0cd8d1cb5bff`, differed from the one before it, `2e820a903599cbad`, only in where it looks for the launcher's kernel (`0x023f9000`). That one differed from `25fcdd3ecc962636`, the one before it, in what POWER held 3 s does (back to the launcher, if that started it) and in that the
screen stays dark until its first picture.

The image holds game data: id Software's shareware DOOM, converted and cut down to E1M1, and the music scores and instrument table taken from
it. DOOM is © 1993 id Software. The data is covered neither by the GPL nor by our licence; it is included on the strength of id Software's
long-standing statement that the shareware data is freely distributable. The original `doom1.wad`, the tools that extract the music and the
scripts for the other maps of episode 1 are in the fork (`wad/`, `tools/music/`, `tools/e1maps/`).
