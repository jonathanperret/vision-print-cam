# The DOOM image

All nine levels of the shareware episode, secret level and ending included: `doom.elf`, the program, and `doom.wad`, the game data. **Both go in the folder `APPS` of the
memory card**; the program may also be started with `cargo vpc launch`, but the data is always read from the card, one level at a time (0.5 to 1 MB
between two levels, 2.2 MB of RAM at most). Without the file, or without a card, the program says so and waits for it.

Instead of `doom.wad` the card may have **the original `doom1.wad`** of the shareware game, version 1.9, exactly as id Software released it, under that name or as `doom.wad`: the camera then
does the conversion itself, 0.8 s more at the start. The same bytes are loaded for all nine levels, and three recorded games go the same way at every step
(emulator, 2026-12-26). **This build ran on the camera** the same day, from RAM, with the original file: the menu, a new game, walking, turning and firing by keys sent over USB, and a
build that plays itself through all nine levels to the end of the episode. Measured there: 1.4 s for the start, 0.2 to 0.4 s for a level. Nobody has watched it or listened to it yet.
Other games' files are refused.
A `doom.wad` made anew differs from the one here in 25 bytes, by 1 each: the rounding of the sounds.

Its source is our fork of the DOOM port,
[Action_Digital_Kids_Camera_DOOM at commit `0cb925e`](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/tree/0cb925e0b9eb307af620d7321fc50789f7f32cb6) (branch `screen-8bit`; GPL v2, see its LICENSE),
built by this repository's [Makefile](Makefile); build `f16c1f718c337f00`. The page's workflow does not build it, so both files are kept here.

Saved games (the level, weapons and ammunition, as on the GBA; not the place in the level) and the settings are in `APPS/doom.sav`, which the game writes.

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
together; and any two or three of the others. DOWN and PRINT beside UP, and UP with any two of BACK, M, PRINT and DOWN but the last two together, on a camera whose calibration
has UP with PRINT and UP with DOWN. Not told: anything beside POWER, and UP and SHUTTER with DOWN or PRINT. UP + SHUTTER + BACK or M rests on computed values, 4 counts apart, not measured ones, and works on the camera ([re/keys](../../re/keys/README.md)). The
decoder was C code in the fork then; since 2026-12-25 it is in Rust, `apx::decoder`, and the game asks `platform_keys()` which keys are down. It uses the
camera's own calibration if the [camera application's settings](../../rust-sdk/camera-app/README.md) left one on the card. The build before this one ran on the second camera (2026-12-25): walking with a turn either way, walking or firing while opening a door, and
walking, firing and turning all worked (owner). This one adds the threes with UP; all five new ones worked there too (owner, same day).

**Sharper since 2026-12-26.** The game's colour numbers go to the screen as they are, with its palette, which the screen's hardware applies
([notes](../../re/compositor.md)). Before, every other column was dropped and four dots shared a colour, which made small text unreadable. In the emulator every dot has the exact colour of
the game's own picture. On the camera, from RAM: all nine levels by themselves, a game played by keys sent over USB, and the picture read back from memory right; a recorded game
runs at 31 pictures a second in place of 26. Nobody has looked at the screen itself yet.

**Tearing.** Builds up to 2026-12-25 tore, a slanted edge best seen when the whole screen flashes (owner, 2026-12-25). Pictures now go out in the panel's own order, at a
moment when its refresh does not cross them (`lcd::send_untorn`). In the emulator the picture is the same dot for dot and the frame rate about the same; on the camera no
tearing is left (owner, 2026-12-25).

An earlier build **ran on the camera** (2026-12-24, launched over USB): a recorded game through E1M1 to E1M8 with its sound, five and a half minutes. The same day a build that plays itself
(`make TOUR=20`, `firmware/port/tour.c` in the fork) went through all nine levels there, the secret one from E1M3 and back to E1M4, to the end of the episode, and a game was saved
to the card. Measured there: 0.5 s to read what is always loaded, 0.2 to 0.4 s for a level (about 2.6 MB/s), 20 to 35 frames per second in the levels, the game itself always at its
35 steps per second. Loading a saved game was tried in the emulator only. The one-level build before the nine levels is in Git up to commit `4d35e28`.

**Recorded games.** A demo of Doom 1.9 (`doom -record`; version 109, 64 KB at most), put on the card as `APPS/doom.lmp`, plays 3 s after the title and each time the title comes back;
any key brings the menu. Three speedruns of the episode match Chocolate Doom at every step (`tools/demo_compare.py` in the fork). They were made with the full game, whose E1M1
differs from the shareware's: with this `doom.wad` they go wrong in the first level. A data file with the full game's E1M1 must not be put in Git.

`doom.wad` is id Software's shareware DOOM: levels and graphics converted for GBADoom, sounds at 8 kHz, music as it is; [wad/README.md](https://github.com/jonathanperret/Action_Digital_Kids_Camera_DOOM/blob/0cb925e0b9eb307af620d7321fc50789f7f32cb6/wad/README.md)
says how it is made. `doom.elf` has the instrument table taken from the same game. DOOM is © 1993 id Software. The data is covered neither by the GPL nor by our licence; it is
included on the strength of id Software's long-standing statement that the shareware data is freely distributable. The original `doom1.wad` is in the fork (`wad/`).

**Memory.** 321 KB are left for the heap (the linker wants 64). GBADoom's table of reciprocals (256 KB) gave way to a division on 2026-12-26: the same numbers, all compared, and
the 3D view takes 14.5 ms instead of 14.2 to 14.3 (measured on the camera before the change, 1256 pictures of id's DEMO1). On the camera, 50 s of the same recorded game: 30.0 pictures a second, 30.1 with the table.
`apx`'s own drawing surface (75 KB) serves only its crash message here.
