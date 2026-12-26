# La Grande Pagaille: history

Moved here from [its README](../../rust-sdk/pagaille/README.md) on 2026-12-26, as it was written. Not instructions.

**Ran on the camera** on 2026-12-24, build `48e8f2c6ebe35dc2`: two minutes of the title's race by itself, read over USB (figures below). Nobody has
played it there yet, nor looked at the screen, heard it or printed. On the web page: `?prog=pagaille`.

## Measured (emulator, 2026-12-24; its timing, not the camera's)

- 14 frames per second on the starting grid with everybody in view, 19 to 29 driving; drawing takes 22 to 59 ms on average, 62 at most.
- Loading a circuit: 0.5 to 0.9 s, the first picture included. No sound underrun.
- Memory: 949 of the 4004 KB for the program and its big buffers; the circuits are on the heap besides.
- Diploma: 512 lines, 23 % heated, 32,768 pulses, longest 118 units, head supply on 12.2 s.
- A lap takes the computer drivers about 60 to 95 s, a race two laps.

## On the camera

2026-12-24, build `48e8f2c6ebe35dc2`, from the program's log (five-second windows), the title's race on Le Bocage for 105 s:

- 12.0 to 15.7 frames per second, the longest frame 95 ms. Drawing takes 49 to 66 ms on average, 78 at most; sending to the screen 7.8 ms.
- The first circuit and picture: 831 ms. Sound: no underrun in 1652 blocks.
