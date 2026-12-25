# What the compositor can do (2026-12-25 and 26)

The question: can the chip turn a picture by itself, so that a program that draws in landscape needs no turning by the CPU to be sent in the panel's order, without a tear? Results: [display.md](../docs/hardware/soc/display.md), [copy.md](../docs/hardware/soc/copy.md).
The program: [rust-sdk/compositor](../rust-sdk/compositor/README.md). Logs from the camera: [second run](compositor/camera-2026-12-25-second.log), [third run](compositor/camera-2026-12-25-third.log); the 4 KB log ring lost the beginning of each.

**It can, in two ways**, both seen on the camera's screen, whole and upright. The compositor's own order 4 turns the picture while it sends it, in the usual 11.8 ms, with no step before and no second buffer. The rotation engine turns 320 x 240 in 1.34 ms into another buffer, every byte as expected, also while the compositor sends.

## Read in the stock firmware

- `0x0203dd14` gives the first pixel's offset for each order (jump table at `0x0206b328`: five entries, for 1 to 5). That is what tells the orders apart.
- `0x0203ddc0` sets the picture's queues up. For orders 4 and 5 it swaps width and height and replaces them by 0 and 3, and the pictures go through the rotation engine first (`0x0203d9ec` → `0x0202dc78`). Why it does not use the compositor's own 4 and 5 is not known.
- `0x020350a8` does the same for an overlay: order 4, rotation engine with its bit 1; else the packer, backwards for order 3.
- `0x0202ed60`, the scaler: both callers ask for 1 to 1. The older note of zoomed views at `0x0202ec94` was wrong: that is the end of the overlay's data routine.

## On the camera

1. First runs: all orders end in 386 to 388 ticks. Enlarging does not end (`a804` = `80800088`, `c80c` = `200`).
2. The rotation engine compared with the CPU: bit 1 clear, no difference. Bit 1 set, two thirds of the time, no colour plane, and 86 bytes of 76800 that differ, the same each time.
3. Enlarging with one thing changed at a time: only `0xc820` = target size makes it end. Then other ratios play no part, and all sizes tried from 1.03 to 3 times end; reductions to a third or less no longer do. I took that for enlarging; the screen showed that it is not (below).
4. The 86 bytes: all were `ff`, all in the last place of a word, all became `fe`. The packer, which marks its runs with `ff` in that place, explains it.

## What the screen showed (2026-12-26)

The twelve pages were photographed with a webcam, from a build with all colours at 30%, or else they are too bright for it.

| Page | Seen |
|---|---|
| 1 | orders 0 to 5 as the first pixels said; 6 coloured bars; 7, which the firmware refuses, the swap about the other diagonal |
| 2 | orders 4 and 5: whole with the sizes c; with a cut off after 44 of 64 lines; with b garbled. Orders 1 to 3 do not turn, so that page says nothing about them |
| 3 | nothing is enlarged or reduced: the picture at its own size with magenta, the memory around it, or a corner of it. So `0xc820` is what is read, not what comes out |
| 4 | overlays, opacity, both palettes, runs: right. Option `20` hides the overlay, and so does a place at -8, -4. An overlay alone stands on black. Order 3 turns the picture and not the overlay |
| 5 | bit 19, and `0xc81c` = 0: no colours. Bits 11 and 12: light blue a little bluer. The others: no difference |
| 6, 12 | plain magenta. **The fault is in our picture**: its first line ends with `fe fe ff ff`, which is a run of 65279 pixels of colour 255, magenta. The run would end on line 205, where the photograph has a faint line. On page 12 it covers 240 of the 320 lines: order 4 does not turn an overlay |
| 7 | sizes a: 240 of the 320 lines, colours wrong |
| 8 | sizes b: stripes |
| 9 | **sizes c: whole and upright** |
| 10 | rotation engine: whole and upright |
| 11 | slanting stripes that repeat every 15 lines: an overlay 256 wide in 240, each line 16 pixels late. The rotation engine should be given 240 bytes a line; not tried |

## Not done

A whole-screen overlay with a good picture, and turned with 240 bytes a line. How the scaler is turned on. Order 4 under load, and from the tearing event.
