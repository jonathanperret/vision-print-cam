# Peripherals that move data

None of this is needed to use the camera; it may save the CPU work. The DMA copy channels, the rotation engine and the run-length encoder (RLE) were tried (M where said); the rest was only read in code (F).

## DMA copy

Memory-to-memory DMA. Three equal channels, at `0x8900`, `0x8910` and `0x8920`; the ROM uses them too. Channel n:

1. Control, `0x8900` + `0x10` x n (so `0x8900`, `0x8910`, `0x8920`) = 8: acknowledge; then 1: on.
2. Control + `4` = source, control + `8` = destination.
3. Control + `c` = bytes − 1: it goes.
4. Wait for bit 1 of the control.

Clean the source from the data cache first and invalidate the destination after. **They cannot read the BootROM** (M). Speed against a loop of loads and stores, alignment
and the longest length are unknown. There is no fill mode that we know of.

## Rotation engine

`0x898c`–`0x89a8`, line 23. **Turns a picture by a quarter to the left**, always that way: the last column of the source becomes the first line of the result (M, every byte compared; sent to the panel, whole and upright). It is what the screen wants: a landscape picture comes out in the
[panel's own order](display.md#tearing-or-when-to-send).

1. Clock gate `0x8844` bit 2 open; bit 3 of `0x8880` cleared, then set (works, M; the cameras as sold use the engine without it, F: [clocks-power.md](clocks-power.md#resets)). `0x898c` = 1, bit 2 to interrupt; **bit 1: one plane of bytes only**, as an overlay (M). `0x89a8` = 1.
2. `0x89a0` = (h − 1) << 16, w − 1 of the source; both even.
3. Source planes in `0x8990`, `0x8994`, multiples of 64; destination in `0x8998`, `0x899c`, multiples of 32. Clean the source from the data cache before, invalidate the destination after.
4. `0x89a4` = bytes from line to line (the stride), divided by 4: destination << 16, source.
5. Bit 31 of `0x898c`: it goes. Bit 0 of `0x89a8`: done; write 1 back.

| 320 x 240, to 256 bytes a line | Ticks of 1/32768 s | Known |
|---|---|---|
| NV21 | 44 (**1.34 ms**) | M |
| one plane of bytes | 30 (0.92 ms) | M |
| one plane of bytes, to 240 bytes a line | 30; 32 with the CPU at work on the RAM meanwhile, which gets less than a tenth of its usual work done | M |
| NV21, while the compositor (display layers) sends a picture | 46, and the picture takes no longer | M |

**With bit 1 a byte `ff` becomes `fe` in the last place of a word of the result** (M: all the 86 bytes that differed), so that it is not taken for the mark of a packed run ([below](#run-length-encoder-at-0xd000)). An overlay has no register for a line's length and must fit the screen, so for one the destination has 240 bytes a line: whole and upright (M). With 256 it came out in
slanting stripes (M). So of the 256 colours only 255 is touched, and only in every fourth line of the landscape picture, where 254 shows instead (M): give 254 and 255 the same colour, or do without 255. To turn the other way, turn, then send with the
compositor's order 3 (F).

## Peripheral at `0x8980`

Three registers: control `0x8980` (0 on, 1, 2), two coordinates in `0x8984`, a size or second place in `0x8988`. Code for the sensor input's errors touches it, so it goes with the picture that comes in (F). The time stamp or a mark? Unknown (?).

## Run-length encoder at `0xd000`

Line 27. **It packs runs of equal bytes**, for the overlays of the screen (the format M):

- a word whose last byte is `ff` is a run: length − 1 in the first two bytes, the value in the third. 1024 times `f9` give `ff 03 f9 ff`.
- any other word is four pixels as they are.

Runs were seen from 20 bytes on; a single word of four equal bytes stays as it is. Data that ends a word with `ff` comes out unchanged, and the compositor reads it as a run (seen).

1. Clock gate `0x8844` bit 1 open. `0xd018` = 1; bit 4: read backwards, which turns a picture by a half (F: the cameras as sold use it so for an overlay shown upside down; **not tried on a camera**: whether the four bytes of each word also change places, as a half turn of pixels of one byte needs, is inferred from that use, I); bits 12 and 13 changed nothing in what it was given (M).
2. `0xd000` = address of the first word of the source, or of the **last** one to read backwards; `0xd004` = words, `0xd008` = destination, `0xd010` = room, in words.
3. `0xd014` = 3: acknowledge. Bit 1 of `0xd018`: it goes.
4. Wait for bit 0 or 1 of `0xd014`, then for bit 1 of `0xd018` to go back to 0. Bit 1 of `0xd014` is a failure (F). `0xd00c` = words written.

1024 and 4032 bytes took 1 and 2 ticks of 1/32768 s (M).

## Second SPI

`0x9010`–`0x9020`; the BootROM can load a program through it, on other pins ([boot.md](boot.md#the-roms-sources)).

- `0x9010`: 0 on, 2 and 4 the mode, 5 receive, 7 done. Set up with mode << 4 | 5.
- `0x9014` data; `0x9018` divider, CPU clock / (2 f) − 1; `0x9020` address, `0x901c` words − 1, starts a DMA.

No device on this camera is known to be on it.

## Parallel output

`0x9024`–`0x903c`, line 26; pins PC5–PC10 with PE1–PE4, or PD4–PD13. Control, a value, a divider, and a DMA by words that starts when `0x9038` is written; bit 0 of `0x9030` done. It looks like a bus for a screen with a memory of its own. Not tried. On this camera
the pins are those of the screen and of the sensors.

## Order of access to the RAM

`0x92a4`–`0x92e0` give each of a dozen users of the PSRAM a priority and a limit, what is usually called bus arbitration (F, I). Which is which is not worked out. Everything on these pages that was measured was measured with the values of [registers.md](registers.md#order-of-access-to-the-psram-0x92800x92e0) in them; what they hold after a reset, and whether a program must write them, is not known.

**Sources.** [What the compositor, the rotation engine and the run-length encoder were seen to do](../../../re/compositor.md); [the ROM against the DMA copy channels](../../../re/bootrom-hidden.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
