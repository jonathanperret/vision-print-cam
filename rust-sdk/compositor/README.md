# compositor: what the screen's compositor can do

A test program for the camera. It writes the registers of the compositor (`0xc800`…), of the rotation engine (`0x898c`…) and of the packer (`0xd000`…) itself, with settings that the driver `jt5295::lcd` does not use. What it found: [display.md](../../docs/hardware/soc/display.md),
[copy.md](../../docs/hardware/soc/copy.md) and [re/compositor.md](../../re/compositor.md). The emulator does what was measured with it: its pages look the same there ([emu/README.md](../../emu/README.md)).
All colours are at 30 % (`nv.rs`, `PERCENT`), or else they are too bright for a webcam.

At the start it measures by itself (10 s), to the log. Then DOWN and UP go through the pages, SHUTTER sends a page again, BACK and PRINT measure again, M measures what sending costs the CPU (10 s), POWER held 2 s leaves. From the computer: `tools/camtest.py --who SESSION rust-sdk/compositor/measure.cam`
(or `costs.cam` for M), once `build/compositor.elf` runs.

Every test picture has red at its top left, green at the top right, yellow at the bottom left, light blue at the bottom right, and a white F. Magenta is memory outside of the picture.

Looked at on the camera on 2026-12-26, in photographs; more in [re/compositor.md](../../re/compositor.md).

| Page | What | Seen on the camera |
|---|---|---|
| 1 | orders 0 to 7, square | 0 to 5 as expected, 6 coloured bars, 7 a swap about the other diagonal |
| 2 | orders 1 to 6, 64 x 44 sent to 44 x 64: rows a, b, c are three guesses at the sizes `0xc820`, `0xc928`, `0xc92c`: all as in memory; all turned; the first as in memory, the others turned | 4 and 5 are whole in row c only |
| 3 | scaler | **no scaling**: pictures at their own size, with the memory around them. 1/3 and 1/4 stop with an error |
| 4 | overlays: nine red bars from clear to opaque, a clear band, red, green, blue, white; overlay 1 with its palette at `0x50400` has light blue for red | right, but for "option 20" and "at -8,-4": no overlay |
| 5 | bits of `0xc818` and registers of unknown use | bit 19 and `c81c=0`: no colours; bits 11 and 12: light blue a little bluer |
| 6 | an overlay alone, whole screen | **whole and upright** (the first build's picture had colour 255 at the end of a line, the mark of a run: plain magenta) |
| 7, 8, 9 | whole picture in the panel's order, turned by order 4, sizes a, b, c | cut and wrong colours; stripes; **whole and upright** |
| 10 | the same, turned by the rotation engine | **whole and upright** |
| 11 | the same with a square of colour 255 and one of 254, turned by the rotation engine to 240 bytes a line, in the panel's order | **whole and upright**; every fourth line of the first square has the colour of 254 (at 256 bytes a line, in the first build: slanting stripes) |
| 12 | the overlay of page 6 with order 4, in the panel's order | garbled: the order does not turn overlays |
