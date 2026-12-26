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

**A trial with the current GBADoom** (2026-12-26). Our engine is a GBADoom of some years ago; the fork's `upstream-2026` has that of 2026 (`7763f5f`) in its place, with our screen, keys, FM music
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

**320 x 240, on the current GBADoom** (2026-12-26). The trial becomes the build of `doom/image` (the fork's `upstream-2026`, `fa190d3`), with the names `APPS/doom.wad` and `APPS/doom.sav`. The 3D view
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
