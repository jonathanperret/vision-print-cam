# The DOOM image: history

Moved here from [its README](../../doom/image/README.md) on 2026-12-26, as it was written. Not instructions.

## The original data file

The same bytes are loaded for all nine levels, and three recorded games go the same way at every step
(emulator, 2026-12-26). **This build ran on the camera** the same day, from RAM, with the original file: the menu, a new game, walking, turning and firing by keys sent over USB, and a
build that plays itself through all nine levels to the end of the episode. Measured there: 1.4 s for the start, 0.2 to 0.4 s for a level. Nobody has watched it or listened to it yet.

What is under the game: until 2026-12-24 that was the C SDK, with
TinyUSB and FatFs.

## Keys

It reads several keys at once (2026-12-24; the combinations tried on the camera all work, owner): UP, SHUTTER or both, each with BACK or M, so walking, turning and firing go
together; and any two or three of the others. DOWN and PRINT beside UP, and UP with any two of BACK, M, PRINT and DOWN but the last two together, on a camera whose calibration
has UP with PRINT and UP with DOWN. Not told: anything beside POWER, and UP and SHUTTER with DOWN or PRINT. UP + SHUTTER + BACK or M rests on computed values, 4 counts apart, not measured ones, and works on the camera ([re/keys](../../re/keys/README.md)). The
decoder was C code in the fork then; since 2026-12-25 it is in Rust, `apx::decoder`, and the game asks `platform_keys()` which keys are down. It uses the
camera's own calibration if the [camera application's settings](../../rust-sdk/camera-app/README.md) left one on the card. The build before this one ran on the second camera (2026-12-25): walking with a turn either way, walking or firing while opening a door, and
walking, firing and turning all worked (owner). This one adds the threes with UP; all five new ones worked there too (owner, same day).

**Tearing.** Builds up to 2026-12-25 tore, a slanted edge best seen when the whole screen flashes (owner, 2026-12-25). Pictures now go out in the panel's own order, at a
moment when its refresh does not cross them (`lcd::send_untorn`). In the emulator the picture is the same dot for dot and the frame rate about the same; on the camera no
tearing is left (owner, 2026-12-25).

An earlier build **ran on the camera** (2026-12-24, launched over USB): a recorded game through E1M1 to E1M8 with its sound, five and a half minutes. The same day a build that plays itself
(`make TOUR=20`, `firmware/port/tour.c` in the fork) went through all nine levels there, the secret one from E1M3 and back to E1M4, to the end of the episode, and a game was saved
to the card. Measured there: 0.5 s to read what is always loaded, 0.2 to 0.4 s for a level (about 2.6 MB/s), 20 to 35 frames per second in the levels, the game itself always at its
35 steps per second. Loading a saved game was tried in the emulator only. The one-level build before the nine levels is in Git up to commit `4d35e28`.

**Memory.** 67.6 KB are left for the heap (the linker wants 64). The table of reciprocals (`m_recip.c`, 256 KB) could go: a division gives the same numbers, all 65,535 compared on the
camera, and the 3D view then takes 14.5 ms instead of 14.2 to 14.3 (1256 pictures of id's DEMO1, 2026-12-26). `apx`'s own drawing surface (75 KB) serves only its crash message here.

**Compiler.** Up to 2026-12-26 the game was compiled by a GCC 16.2.1 of its own, with picolibc, downloaded by the Makefile from the release `toolchain-20261221-c2d557d` and
published for macOS only. Since then it is compiled by the GCC 17 that the Rust compiler goes through (rust-lang's fork), which already had its C front end; picolibc 1.8.12 and libgcc
were added to that toolchain (release `toolchain-20261226-f0541b1`, macOS arm64 and Linux x64 and arm64). Compared on Linux x64, in the emulator, both built the same day from the
fork's `b7da8d2`: 950,592 bytes of code against 950,092; over a 30 s session (title, menu, new game, walking, turning) the same frame counts, the same free heap, and the same
picture at 25 s, byte for byte. The game built this way has not run on the camera.

**Colour numbers to the screen** (2026-12-26). Pictures were sent as NV21, one colour for four dots and every other column of the text left out: small text was a blur. Now the palette
is in the screen's hardware. The picture is the game's own at every dot (emulator, compared), and read back right from the camera's memory. Making one takes 5.2 ms there in place of
8.85; 55 s of the same recorded game: 1718 pictures in place of 1430, 31 a second in place of 26. Build `c822aaaa742943c7`, from RAM.

**The table of reciprocals is gone** (2026-12-26): a division, the same for all 65,537 entries. 321 KB for the heap in place of 65. On the camera, from RAM, 50 s of the same recorded
game: 30.0 pictures a second, 30.1 with the table; no error, no gap in the sound. Build `f16c1f718c337f00`, by the old compiler.

Merged with main and built by the GCC 17 (build `7c6a4402e32efc72`), the same game ran on the camera the same day, from RAM: 29.9 pictures a second, no error, no gap in the sound.

**Volume, sounds and lifts** (2026-12-26). The game set the speaker to 70% whatever the camera's settings said; now it follows them (`apx::volume`). In the emulator: 0, 28 and 100% for the
settings 0, 2 and 7, 70% without the file. Two faults of GBADoom, both corrected upstream since our copy (`7763f5f`, `11f9914`, `011eb16`): the test for "this sound still plays" was the
wrong way round, so that a new sound could take the place of one just begun; and the lists of moving lifts and ceilings were linked wrongly, and wrote to freed memory when two moved at once.
The lists' code alone, on the computer: wrong at once before, right through 200,000 random starts and ends now. In the emulator all nine levels to the end; on the camera, from RAM, 45 s of
the recorded game without an error or a gap in the sound, 29 pictures a second (build `36f2ceb0cb813e4e`). There, with the setting at 1 of 7, the speaker
was at 14% (read from memory).

**320 x 200, a dot for a dot** (2026-12-26). The engine drew 240 x 160, stretched to 320 x 216, with GBADoom's own status bar; it now draws DOOM's 320 x 200, with the
original bar and positions (the fork's `native-320`, `62e6dc7`). In the emulator: still scenes the same as the engine's picture at every dot, all nine levels to the end,
and the recorded game (5027 steps) in step with the build before. On the camera, from RAM (build `e11e72363c865ebc`), 50 s of the same recorded game: 26.4 pictures a second (29.9 before,
with 56 % of the dots); 25.5 with high detail; no error, no gap in the sound. The picture was read back right from the camera's memory. 306 KB for the heap in place of 321.
Rows of the picture are 336 bytes apart and not 320, for the cache. On the camera, per picture:

| Row | 3D view, a wall close up | 3D view, the first room | Copy in the panel's order | The recorded game |
|---|---|---|---|---|
| 320 bytes | 17.9 ms | 23.0 ms | 7.6 ms | 21.6 pictures a second |
| 336 bytes | 10.8 ms | 22.9 ms | 4.6 ms | 26.4 pictures a second |

Merged with the volume, sound and lift corrections (the fork's `0afaf02`) it ran on the camera the same day, from RAM (build `927709b3dfd1a581`): 40 s without an error or a gap
in the sound.

**A trial with the current GBADoom** (2026-12-26). Our engine is a GBADoom of some years ago; the fork's `upstream-2026` (since deleted, its commits are in `doom1-wad`) has that of 2026 (`7763f5f`) in its place, with our screen, keys, FM music
and mixer. It reads another data file, `APPS/doom2026.wad`: upstream's converter, then the fork's `tools/pack_upstream.py`, which gives each level the wall columns of its own walls only (all
together they take 955 KB). Not on main. Not carried over: recorded games, the original `doom1.wad` read on the camera, the melt between scenes. New to the eye: it gets darker with distance.

Six still views of E1M1, each drawn 100 times, two runs of each build on the camera, from RAM (the fork's `make BENCH=1`), means:

| | 3D view, before | 3D view, trial | Frames per second, before | Frames per second, trial |
|---|---|---|---|---|
| 240 x 160 (against `72210e2`) | 14.2 ms | 10.9 ms | 39.0 | 45.0 |
| 320 x 200 (against `0afaf02`) | 18.8 ms | 14.8 ms | 33.5 | 39.9 |

The emulator has it the other way round (12.4 ms before, 14.4 in the trial, at 320 x 200): it cannot be used to compare the two. At 320 x 200 all nine levels ran to the end on the camera by
themselves (`make TOUR=5`), without an error, 30 to 33 frames per second in the levels from E1M2 on, 24 to 27 before. A gap in the sound at each level came from the CRC of a whole group
in one go; computed per chunk, there is none. The largest level (E1M3) needs 2531 KB, and 114 KB are left for the heap, 304 before. Build `9a6281c33ec61edb`.

**320 x 240, on the current GBADoom** (2026-12-26). The trial becomes the build of `doom/image` (the fork's `fa190d3`, now in `doom1-wad`), with the names `APPS/doom.wad` and `APPS/doom.sav`. The 3D view
has 208 rows in place of 168, and a vertical projection of 192 in place of 160, for DOOM's 4:3 proportions; DOOM's full-screen pictures and menus stay 320 x 200, centred. The platform library
allowed 224 rows, a limit of NV21 only: colour numbers may now have all 240. The melt between scenes is back, without a second buffer: the old picture is taken from the one sent
last. `GbaWadUtil`'s output is in the fork, because the converter needs Qt and GitHub's build does not have it.

The same six views as above, on the camera, from RAM, means of two runs (volume at 1 of 7, 14 % read from memory):

| | 3D view, 320 x 200 | 3D view, 320 x 240 | Frames per second, 320 x 200 | Frames per second, 320 x 240 |
|---|---|---|---|---|
| start | 19.2 ms | 21.2 ms | 38.2 | 33.5 |
| wall | 9.1 ms | 9.8 ms | 50.3 | 50.0 |
| pool | 15.3 ms | 16.9 ms | 42.0 | 35.4 |
| hall | 8.7 ms | 8.9 ms | 49.8 | 49.7 |
| yard | 18.3 ms | 20.2 ms | 34.4 | 29.0 |
| zigzag | 18.1 ms | 19.7 ms | 32.0 | 29.0 |
| mean | 14.8 ms | 16.1 ms | 39.9 | 35.9 |

All nine levels ran to the end on the camera (`make TOUR=5`), without an error, 30 to 35 frames per second from E1M2 on, one audio underrun in 2 minutes. A saved game of the engine before loads (emulator). 98 KB
are left for the heap; a screen capture over USB took 115 KB, and takes 78 KB for a picture of colour numbers now. Build `1c07ba67ecab4132`.

**The original doom1.wad again** (2026-12-26). The build of `doom/image` (the fork's `doom1-wad`, `9791a63`) reads id Software's file, unmodified, in place of the converted `doom.wad`: `port/wad.c` and
`port/wad_convert.c` do on the camera, while loading, what `GbaWadUtil` and `tools/pack_upstream.py` did on the computer. The engine tables which upstream's converter puts in the file (`infotables.cpp`)
are compiled in. The file is recognised by its length, its number of lumps and the CRC-32 of its directory.

Compared on the computer with the converted file: every map lump, sprite, flat, picture, music and palette is byte for byte the same; sides name the same textures; the columns of every wall texture are the same.
Sounds are the file's samples at their own rate (11,025 Hz, one at 22,050) and no longer resampled to 13,379 Hz. **`pack_upstream.py` had a bug**, which this removes: it used texture numbers of
the original list on the converted, shorter one, so some doors, switches and computer walls showed another texture's columns, on every level (`SW1STRTN` and `TEKWALL1` on E1M1, for instance).
200 damaged files under the address sanitizer (the fork's `make check`): no error. In the emulator, the same six views are pixel for pixel those of the build before.

On the camera, from RAM, volume at 1. Frames per second are for the whole picture; "before" is one run, "after" the mean of two:

| | 3D view, before | 3D view, after | Frames per second, before | Frames per second, after |
|---|---|---|---|---|
| start | 21.2 ms | 21.7 ms | 33.5 | 33.0 |
| wall | 9.8 ms | 10.4 ms | 50.4 | 50.1 |
| pool | 16.9 ms | 17.2 ms | 35.2 | 34.8 |
| hall | 8.9 ms | 9.7 ms | 49.9 | 49.5 |
| yard | 20.2 ms | 20.4 ms | 29.0 | 28.6 |
| zigzag | 19.7 ms | 19.9 ms | 29.0 | 28.8 |
| mean | 16.1 ms | 16.5 ms | 35.9 | 35.5 |

The cause of the difference is not established.

| Loading | Start | E1M1 | E1M2 | E1M3 | E1M4 | E1M5 | E1M6 | E1M7 | E1M8 | E1M9 |
|---|---|---|---|---|---|---|---|---|---|---|
| before | 633 ms | 220 ms | 376 ms | 381 ms | 371 ms | 332 ms | 337 ms | 317 ms | 289 ms | 209 ms |
| after | 617 ms | 407 ms | 688 ms | 689 ms | 640 ms | 528 ms | 599 ms | 520 ms | 386 ms | 324 ms |

All nine levels ran to the end (`make TOUR=5`), 30 to 35 frames per second, no audio underrun in 2 minutes; one in each run of the six views. 137 KB are left for the heap, 98 before. Builds `1330613a3c7817ba`
(tour) and `2d5a2c9e2d032e89` (one of the two runs of the views).

**Portals** (2026-12-27). The fork's `doom1-wad`, `804eb97`: a line of type 244, Boom's silent line teleporter, shows what is behind its other line. The renderer treats it as a wall that
leaves its opening free, then draws the map again in that opening from where the teleporter would put the player, up to three portals one behind another. The view through a portal was compared
in the emulator with the view from the far side: apart from single pixels, only the light on the weapon differs. A first version let sprites behind the portal's line show through; it now hides them as a wall does.

On the camera, from RAM, volume at 1, with the small map of `wad/portals` (build `ce08c5b65849ad37`), the mean of 100 frames a spot:

| | 3D view | Whole picture |
|---|---|---|
| yard, facing the hut | 16.2 ms | 24.3 ms |
| at the hut's door (a portal) | 14.4 ms | 22.3 ms |
| in the corridor behind it | 13.1 ms | 23.6 ms |
| endless hallway, middle | 18.5 ms | 33.1 ms |
| endless hallway, near its end | 16.5 ms | 30.3 ms |

E1M1's start, the mean of four directions: view 14.6 ms with the portal code and 14.4 ms without, whole picture 24.3 and 24.5 ms (builds `96f0b5f863085821` and `b5495e7382016a73`).

## A faster CPU

2026-12-27, on the camera, from RAM, the start of the full MYHOUSE map (its first area). First by a test in the game's C code that wrote the PLL itself (since removed: C code does not touch the
hardware, owner): view 106.5 ms at 144 MHz, 92.1 at 192, 88.9 at 208, the picture right each time. At 216 USB dropped out, since the clock was changed under a live link; the game ran on (owner). With USB
detached first, right pictures up to 288 MHz, but no faster above 224. The RAM's PLL raised to 108 to 133 MHz: a crash.

Then `apx::cpu::faster()`, 192 MHz, chosen because sound comes out at exactly its rates: mean view of five places 83.4 ms at 144 MHz and 70.4 at 192, the speaker 47 blocks of 1024 samples in 3 s, no underruns
(builds `6a4b6f6ad823763c`, `b743afe5ad8c6b43`). Started from the application's menu, the game ran at 192 MHz, and the application was at 144 again afterwards (`info`); the same after a small Rust program, by its
normal end and by a hang that the watchdog ended (`rust-sdk/examples/src/faster.rs` is made from it, without the hang).

## MYHOUSE.WAD

2026-12-29. The fork's branch `myhouse` (`a629d30`) is public. It has `doom1-wad` (`b3dcf11`) merged into
it: without options it builds the game of `doom/image`, with `make MYHOUSE=1` the program for
MYHOUSE.WAD. Checked in the emulator: the nine levels of the first played by itself to the ending, and
the second walked from the start to Underhalls with all eight artifacts (build `19b662b5b2349e0e`).
On the camera, an earlier build of the branch: the same walk up to 8 steps before the exit, stopped by
the owner; a median of 18 frames per second, 7.5 at least and 35 at most.
