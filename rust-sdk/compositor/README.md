# compositor: what the screen's compositor can do

A test program for the camera. It writes the registers of the compositor (`0xc800`…), of the rotation engine (`0x898c`…) and of the packer (`0xd000`…) itself, with settings that the driver `jt5295::lcd` does not use. What it found: [display.md](../../docs/hardware/soc/display.md),
[copy.md](../../docs/hardware/soc/copy.md) and [re/compositor.md](../../re/compositor.md). In the emulator it only shows that it runs: the emulator models none of this.

At the start it measures by itself (10 s), to the log. Then DOWN and UP go through the pages, SHUTTER sends a page again, BACK and PRINT measure again, POWER held 2 s leaves. From the computer: `tools/camtest.py --who SESSION rust-sdk/compositor/measure.cam`,
once `build/compositor.elf` runs.

Every test picture has red at its top left, green at the top right, yellow at the bottom left, light blue at the bottom right, and a white F. Magenta is memory outside of the picture.

| Page | What | To look at |
|---|---|---|
| 1 | orders 0 to 7, square | which corner is where, is the F mirrored |
| 2 | orders 1 to 6, 64 x 44 sent to 44 x 64: rows a, b, c are three guesses at the sizes (`0xc820`, `0xc928`, `0xc92c`: all as in memory; all turned; the first as in memory) | which are whole |
| 3 | scaler (1/3 and 1/4 stop with an error) | whole or not; soft or in blocks, across and down |
| 4 | overlays: nine red bars from clear to opaque, a clear band, red, green, blue, white. "overlay 1" has light blue for red if its palette is at `0x50400` | bars, colours, what moves with the order and the scaler |
| 5 | bits of `0xc818` and registers of unknown use | which differ from "as usual" |
| 6 | an overlay alone, whole screen: red square at the top left, white F | upright? |
| 7, 8, 9 | whole picture in the panel's order, turned by order 4, sizes a, b, c | upright and whole? |
| 10 | the same, turned by the rotation engine | upright and whole? |
| 11 | the overlay of page 6, turned by the rotation engine, in the panel's order | same as page 6? |
| 12 | the overlay of page 6 with order 4, in the panel's order | same as page 6? |
