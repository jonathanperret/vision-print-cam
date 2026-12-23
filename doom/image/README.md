# The DOOM image

`DOOM.APX`, for `/APPS` on a memory card, `tools/ramlaunch.py`, the emulator and its web page. Its source is our fork of the DOOM port,
[Action_Digital_Kids_Camera_DOOM at commit `f2be410`](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/f2be41068652f5dd502b20358bb16f572f1e8366) (GPL v2, see its LICENSE),
built with `appotech-sdk` at `8f4fb00`; build `726b292c702efab7`. The page's workflow does not build it, so the image is kept here.

To rebuild it, from the top folder:

```sh
make -C doom/image                                                # downloads the fork at that commit into doom/image/build/
make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM   # or uses your own copy as it is
```

It needs the C toolchain and TinyUSB in `appotech-sdk`, and Python with `pyelftools` (see the main README). After a change in the fork, push
it, then put the new commit in the [Makefile](Makefile) and the commit and build ID here. The build date is in the image, so two builds of
the same source differ by a few bytes.

This build differs from `769c297270a7a9a8`, the one before it, only in its build ID, date and checksums.

The image holds game data: id Software's shareware DOOM, converted and cut down to E1M1, and the music scores and instrument table taken from
it. DOOM is © 1993 id Software. The data is covered neither by the GPL nor by our licence; it is included on the strength of id Software's
long-standing statement that the shareware data is freely distributable. The original `doom1.wad`, the tools that extract the music and the
scripts for the other maps of episode 1 are in the fork (`wad/`, `tools/music/`, `tools/e1maps/`).
