# The DOOM image

All nine levels of the shareware episode, secret level and ending included: `doom.elf`, the program, and `doom.wad`, the game data. **Both go in the folder `APPS` of the
memory card**; the program may also be started with `cargo vpc launch`, but the data is always read from the card, one level at a time (0.5 to 1 MB
between two levels, 2.2 MB of RAM at most). Without the file, or without a card, the program says so and waits for it.

Instead of `doom.wad` the card may have **the original `doom1.wad`** of the shareware game, version 1.9, exactly as id Software released it, under that name or as `doom.wad`: the camera then
does the conversion itself, 0.8 s more at the start. 
Other games' files are refused.
Two builds of `doom.wad` may differ in some 25 bytes, by 1 each: the rounding of the sounds.

Its source is our fork of the DOOM port,
[Action_Digital_Kids_Camera_DOOM at commit `0afaf02`](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/0afaf028a00ad215999c03bb29ef0078da3f9d30) (branch `native-320`; GPL v2, see its LICENSE),
built by this repository's [Makefile](Makefile). Neither file is in Git: the workflow of the [web page](https://code.jonathanperret.net/vision-print-cam/) builds them, and
the page has them to download.

Saved games (the level, weapons and ammunition, as on the GBA; not the place in the level) and the settings are in `APPS/doom.sav`, which the game writes.

The game is C. All that is under it is Rust, from this repository: [rust-sdk/doom-platform](../../rust-sdk/doom-platform/platform.h), a static library on
`apx` and `jt5295`, with the start-up code, clock, screen, sound, keys, USB link, heap and the way back to the launcher.

To build it, wherever `cargo vpc setup` has put the compiler, from the top folder; both files are then in `doom/image/build/`:

```sh
make -C doom/image                                                # downloads the fork at that commit into doom/image/build/
make -C doom/image SRC=/path/to/Action_Digital_Kids_Camera_DOOM   # or uses your own copy as it is
```

It is the one program here in C: its C compiler is the GCC that the Rust compiler goes through, which comes with a C library (picolibc) for it: both are those of `cargo vpc setup`. After a change in the fork, push
it, then put the new commit in the [Makefile](Makefile) and here; a change in `rust-sdk/` changes the build too. The build date is in the image, so two builds
of the same source on different days differ.

It reads several keys at once: UP, SHUTTER or both, each with BACK or M, so walking, turning and firing go together; and any two or three of the others.
DOWN and PRINT beside UP work on a camera whose calibration tells them apart. Not told: anything beside POWER, and UP and SHUTTER with DOWN or PRINT. The keys are
decoded by `apx::decoder` ([re/keys](../../re/keys/README.md)); the game asks `platform_keys()` which are down. It uses the camera's own calibration if the
[camera application's settings](../../rust-sdk/camera-app/README.md) left one on the card.

**Volume.** The speaker is at the volume of the camera application's settings (`/CAMERA.CFG` on the card, read at the start; 70% without). The two levels of the game's own
sound menu, effects and music, come on top of it.

**Recorded games.** A demo of Doom 1.9 (`doom -record`; version 109, 64 KB at most), put on the card as `APPS/doom.lmp`, plays 3 s after the title and each time the title comes back;
any key brings the menu. Three speedruns of the episode match Chocolate Doom at every step (`tools/demo_compare.py` in the fork). They were made with the full game, whose E1M1
differs from the shareware's: with this `doom.wad` they go wrong in the first level. A data file with the full game's E1M1 must not be put in Git.

`doom.wad` is id Software's shareware DOOM: levels and graphics converted for GBADoom, sounds at 8 kHz, music as it is; [wad/README.md](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/blob/0afaf028a00ad215999c03bb29ef0078da3f9d30/wad/README.md)
says how it is made. `doom.elf` has the instrument table taken from the same game. DOOM is © 1993 id Software. The data is covered neither by the GPL nor by our licence; it is
included on the strength of id Software's long-standing statement that the shareware data is freely distributable. The original `doom1.wad` is in the fork (`wad/`).

**Memory.** Some 306 KB are left for the heap (the linker wants 64).

**Screen.** The picture is DOOM's own, 320 x 200, and each dot of it is one of the screen's, between two black bands of 20 rows. The 3D view has 160 columns, two dots
wide each; with "Graphic detail: high" in the options, monsters, things and the weapon have all 320, and the walls every column of their textures. The game's colour numbers go to the screen as they are, with its
palette in the hardware (`lcd::send_colours_untorn`).

What was tried and measured, with dates and builds: [history](../../docs/history/doom.md).
