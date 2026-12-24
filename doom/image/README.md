# The DOOM image

`doom.elf`, for `/APPS` on a memory card, `cargo vpc launch`, the emulator and its web page. Its source is our fork of the DOOM port,
[Action_Digital_Kids_Camera_DOOM at commit `cdde892`](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/cdde8927c7e65f38b2ac5b331f09859719b0b996) (branch `pure-rust`; GPL v2, see its LICENSE),
built by this repository's [Makefile](Makefile); build `8fd7432f66fca365`. The page's workflow does not build it, so the image is kept here.

The game is C. All that is under it is Rust, from this repository: [rust-sdk/doom-platform](../../rust-sdk/doom-platform/platform.h), a static library on
`apx` and `jt5295`, with the start-up code, clock, screen, sound, keys, USB link, heap and the way back to the launcher. Until 2026-12-24 that was the C SDK, with
TinyUSB and FatFs.

To rebuild it, from the top folder:

```sh
make -C doom/image                                                # downloads the fork at that commit into doom/image/build/
make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM   # or uses your own copy as it is
```

It is the one program here in C: the [Makefile](Makefile) also downloads the C compiler and C library (picolibc) it needs; the Rust compiler is that of `cargo vpc setup`. After a change in the fork, push
it, then put the new commit in the [Makefile](Makefile) and the commit and build ID here; a change in `rust-sdk/` changes the build too. The build date is in the image, so two builds
of the same source on different days differ.

It reads several keys at once (2026-12-24; the combinations tried on the camera all work, owner): UP, SHUTTER or both, each with BACK or M, so walking, turning and firing go
together; SHUTTER with DOWN; and DOWN, BACK, M and PRINT two at a time. Not told: PRINT or DOWN beside UP, PRINT beside SHUTTER (the first key counts), anything
beside POWER. UP + SHUTTER + BACK or M rests on computed values, 4 counts apart, not measured ones, and works on the camera ([re/keys](../../re/keys/README.md)). The
decoder is `firmware/port/ladder_vision211646.h` in the fork. That was the build before, `aac05033b052d508`; this one has the same decoder, on readings from the Rust driver.

This build is **emulator only so far**. There, over the same 45 s of play (`--te-ms 19.04`), it draws 33.9 to 35.0 frames per second in
the stretches of 5 s after the start of the map, where `aac05033b052d508` drew 31.7 to 35.0.

The image holds game data: id Software's shareware DOOM, converted and cut down to E1M1, and the music scores and instrument table taken from
it. DOOM is © 1993 id Software. The data is covered neither by the GPL nor by our licence; it is included on the strength of id Software's
long-standing statement that the shareware data is freely distributable. The original `doom1.wad`, the tools that extract the music and the
scripts for the other maps of episode 1 are in the fork (`wad/`, `tools/music/`, `tools/e1maps/`).
