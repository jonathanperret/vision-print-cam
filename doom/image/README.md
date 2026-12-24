# The DOOM image

`doom.elf`, for `/APPS` on a memory card, `cargo vpc launch`, the emulator and its web page. Its source is our fork of the DOOM port,
[Action_Digital_Kids_Camera_DOOM at commit `047500e`](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/047500e62ad274599cf1519c61f1171294006340) (GPL v2, see its LICENSE),
built with [`appotech-sdk` at commit `c7cf282`](https://github.com/jonathanperret/appotech-sdk/tree/c7cf28290fe3c187b5fe88e49c90e48ccd6cc406) and written by this repository's
[tools/program_file.py](../../tools/program_file.py) and [Makefile](Makefile); build `41fc0cd8d1cb5bff`. The page's workflow does not build it, so the image is kept here.

To rebuild it, from the top folder:

```sh
make -C doom/image                                                # downloads the fork at that commit into doom/image/build/
make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM   # or uses your own copy as it is
```

It is the one program here in C: the [Makefile](Makefile) also downloads the C library and compiler it needs. Python with `pyelftools` must be there. After a change in the fork, push
it, then put the new commit in the [Makefile](Makefile) and the commit and build ID here. The build date is in the image, so two builds of
the same source differ by a few bytes.

It differs from the build before, `2e820a903599cbad`, only in where it looks for the launcher's kernel (`0x023f9000`). That one differed from `25fcdd3ecc962636`, the one before it, in what POWER held 3 s does (back to the launcher, if that started it) and in that the
screen stays dark until its first picture.

The image holds game data: id Software's shareware DOOM, converted and cut down to E1M1, and the music scores and instrument table taken from
it. DOOM is © 1993 id Software. The data is covered neither by the GPL nor by our licence; it is included on the strength of id Software's
long-standing statement that the shareware data is freely distributable. The original `doom1.wad`, the tools that extract the music and the
scripts for the other maps of episode 1 are in the fork (`wad/`, `tools/music/`, `tools/e1maps/`).
