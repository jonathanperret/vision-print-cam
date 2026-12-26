# The screen's refresh rate

What [the reference](../docs/hardware/camera/screen.md#timing) says of command `b1` comes from here. Camera, programs launched from RAM, 2026-12-26.

- The period is that of the TE line, averaged over four events. `b1` alone changed nothing in ten settings; between `fd 06 08` and `fd fa fc` (datasheet, 7.2.44) it did at once.
- Pictures judged from two films of the owner's, of three objects crossing the screen in a whole-screen overlay sent at each TE event. The first test had the divider `05` and a faster bus
  together, and was first taken for a success because every picture was sent and every event came: only the film showed that the screen was blank but for its first line. The second changed one
  thing at a time: `05` is wrong at the usual bus speed too, and 82.5 Hz is right with the bus divider 8.
- A whole picture with the bus divider 8: 291 ticks, 8.9 ms.
- DOOM at 70.6 Hz, two refreshes for each of its 35 steps a second: "works, but doesn't really feel different" (owner). 30.1 pictures a second, 29.9 at the usual rate. Not kept.
