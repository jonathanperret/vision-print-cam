# Sunday Drive: history

Moved here from [its README](../../rust-sdk/drive/README.md) on 2026-12-26, as it was written. Not instructions.

**Ran on the camera** on 2026-12-23, build `f1c0a1d16afd47e5`: everything works (figures below, "On the camera"). The one here,
`b09967d17d01b08b` (`cce7e6cf58a32291` until it could go back to the launcher, `02613229199cdb32` until the change of file format of 2026-12-24), has the printer in Rust, sets its pins up for a start from the flash and puts the UART on no pin. The owner tested the game
again the same evening, "it works perfectly" (build not noted, presumably `02613229199cdb32`). Town, names,
sounds and drawings are made up here. On the web page: `?prog=drive`.

## Keys

Until 2026-12-25 the game had its own detection of keys beside UP.

The horn follows the same keys as
  the rest (until 2026-12-25 it had its own test), 7 ms after the press in the emulator (5 to 13), and `apx::sound` starts a sound 2 ms ahead of the one being played, in what is already mixed.
  From press to horn, before 2026-12-25: about 190 ms at first (170 to 230 on the owner's recording of the camera, 158 to 216 in the emulator); 4 to 10 in the
  emulator since 2026-12-24, and 6 to 13 on the camera (five presses recorded by the owner, to 2 or 3 ms: the key's own click covers the
  first milliseconds; no crackle). Letting go takes 40: the decoder decides, so that a bouncing contact does not sound twice. In all it costs
  0.6 frame per second in 17.5.

## Measured (emu, 2026-12-23; the emulator's timing, not the camera's)

The frame times below were taken before the emulator modelled the camera's caches. With the later model (branch `check/emu-timing`), the
image that ran on the camera and this one both run at 11 to 19 frames per second on the title screen.

- Six minutes of town by itself, day and night, 12,242 frames: 28 to 45 frames per second over five-second windows, mean 35. 63 % of the
  frames under 30 ms, 34 % 30 to 35 ms, 3 % 35 to 40 ms, longest 38 ms. The ring road runs at 40 to 49.
- A frame: drawing 20.4 ms on average, 28.2 at most; colours to NV21 6.4 ms (`apx`; with the emulator's later model of the caches 14.0 ms, and 7.6 since the conversion of 2026-12-24). In the profile, filling
  polygons takes about 37 % of all time.
- Sound: no underrun in these runs.
- Memory: 1047 of the 4004 KB for the program and its heap, 192 KB of it the printer buffer and 368 KB the other buffers (`../apx/apx.ld`); the town is about 130 KB of the program.
- Postcard: 500 lines, 23 % heated, 32,000 pulses, longest 119 units (cap 120), head supply on 9.3 s; the passes the head got are those
  the stock loop would give, none differs. No paper, paper running out, hot head, wrong pins: refused or stopped as in photo-print.

## On the camera

2026-12-23, build `f1c0a1d16afd47e5`, driven by the owner for about two minutes, from the program's log (five-second windows):

- 11 to 15 frames per second in the middle of town, 17 to 20 on the outer roads, up to 25 where little is in view; 29 to 30 in the menu.
  Drawing takes 18 to 61 ms of a driving frame, sending it to the screen 14.3 ms. The slowest frame took 99 ms.
- Sound: one underrun in 2251 blocks.
- Postcard: 500 lines and the 80-line feed, 32,000 pulses, longest 119 units, head supply on 11.0 s; thermistor 803 at the start, 749 at the lowest.

The table of speed steps in the README: emulator, driving ahead, 2026-12-24.

## Speed

**On the camera** (2026-12-24), the ride by itself on the title screen, first ten seconds: 13.3 and 13.2 before, 17.5 and 17.0 with all this, of
which the on-chip RAM 2 (15.5 and 15.1 without it). Those builds still had the C SDK; with the Rust drivers, in the emulator, 14.4 before and
19.2 after; on another camera (2026-12-25, a build that tests itself), 18.6 with its menu open, and a complete postcard, the on-chip code intact after it.
Since then [code-inside.ld](../../rust-sdk/drive/code-inside.ld) stops at `0x4cff`, 6 KB, to leave the BootROM's stack and variables alone: in the emulator 15.3 without all this and
18.8 with; on the camera (build `50e2b2dce4df1a7b`, title screen) 18.0 and 17.1, no sound underrun. Only a game's own functions may go there: the start-up runs before `main` puts them in
place (`vpc` refuses others). The on-chip RAM and what is free in it: `re/cpu.md`. Three scenes choose the order and the functions ([order-scenes](../../rust-sdk/drive/order-scenes), `../order.sh drive`); three others gain as
much. Compiling `core/` for size (`opt-level = "s"`) made it slower.

## Where `rust-sdk/drive/README.md` spoke of the C SDK

The lines as they were until 2026-12-26:

- next, inlined, because the functions of the SDK called that often cost the instruction cache more than one frame per second). The horn follows the same keys as
