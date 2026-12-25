# Blocks that move data

Everything here but the first section is known only from the stock firmware's code (F). None of it is needed to use the camera; it may save the CPU work.

## Memory copy

Three equal channels, at `0x8900`, `0x8910` and `0x8920`; the stock firmware's routine is at `0x020277cc`, the ROM uses them too. Channel n:

1. `0x8900` + 10 n = 8: acknowledge; then 1: on.
2. +4 = source, +8 = destination.
3. +c = bytes − 1: it goes.
4. Wait for bit 1 of the control.

Clean the source from the data cache first and drop the destination after. Used on the camera by [romread](../../../rust-sdk/romread) (it reads the ROM's hidden KiB as zeros, as the CPU does: M in [bootrom-hidden.md](../../../re/bootrom-hidden.md)). Speed against a loop of loads and stores, alignment
and the longest length are unknown. There is no fill mode that we know of.

## Rotation engine

`0x898c`–`0x89a8`, line 23. Turns an NV21 picture by a quarter, one way or the other; the stock firmware's use is at `0x0202dc5c`–`0x0202dd58`.

1. `0x898c` = 1, bit 1 for the direction, bit 2 to interrupt. `0x89a8` = 1.
2. `0x89a0` = (h − 1) << 16, w − 1; both even.
3. Source planes in `0x8990`, `0x8994`, multiples of 64; destination in `0x8998`, `0x899c`, multiples of 32.
4. `0x89a4` = bytes from line to line, divided by 4, of source and destination.
5. Bit 31 of `0x898c`: it goes. Bit 0 of `0x89a8`: done; write 1 back.

Which direction is which is an [open question](../open-questions.md).

## Block at `0x8980`

Three registers: control `0x8980` (0 on, 1, 2), two coordinates in `0x8984`, a size or second place in `0x8988`. Set by `0x0202d834`, turned on by `0x0202d8b0`; the error handler of the sensor input calls `0x0202d8f4` on it, so it goes with the picture that comes in. The time stamp or a mark? Unknown (?).

## Block at `0xd000`

Line 27; `0x0202df14` waits for the end, `0x0202e080` returns at once. It reads a list of words and writes another, longer or shorter, whose length it tells: a packer or unpacker for the overlays of the screen, by the place of its calls (I). The format is unknown.

1. `0xd018` = 1, bit 4 for the direction.
2. `0xd000` = address of the **last** word of the source, `0xd004` = words, `0xd008` = destination, `0xd010` = room, in words.
3. `0xd014` = 3: acknowledge. Bit 1 of `0xd018`: it goes.
4. Wait for `0xd014` bits 1:0 and for bit 1 of `0xd018` to go back to 0. `0xd00c` = words written.

## Second SPI

`0x9010`–`0x9020`, `0x0202a37c`–`0x0202a654`; the BootROM can look for a flash on it, on other pins.

- `0x9010`: 0 on, 2 and 4 the mode, 5 receive, 7 done. Set up with mode << 4 | 5.
- `0x9014` data; `0x9018` divider, clock / (2 f) − 1; `0x9020` address, `0x901c` words − 1, starts a DMA.

No device on this camera is known to be on it.

## Parallel output

`0x9024`–`0x903c`, line 26, `0x0202d99c`…; pins PC5–PC10 with PE1–PE4, or PD4–PD13. Control, a value, a divider, and a DMA by words that starts when `0x9038` is written; bit 0 of `0x9030` done. It looks like a bus for a screen with a memory of its own. **Nothing in the stock firmware calls it.** On this camera
the pins are those of the screen and of the sensors.

## Order of access to the RAM

`0x92a4`–`0x92e0` give each of a dozen users of the RAM chip a priority and a limit (`0x02027c68`). Which is which is not worked out; the values the stock firmware leaves are in [registers.md](registers.md).
