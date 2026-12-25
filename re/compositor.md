# What the compositor can do (2026-12-25)

The question: can the chip turn a picture by itself, so that a program that draws in landscape needs no turning by the CPU to be sent in the panel's order, without a tear? Results: [display.md](../docs/hardware/soc/display.md), [copy.md](../docs/hardware/soc/copy.md).
The program: [rust-sdk/compositor](../rust-sdk/compositor/README.md). Logs from the camera: [second run](compositor/camera-2026-12-25-second.log), [third run](compositor/camera-2026-12-25-third.log); the 4 KB log ring lost the beginning of each.

**It can, with the rotation engine**: 1.34 ms for 320 x 240, every byte as expected, also while the compositor sends. The compositor's own order 4 may do it with no step before; its transfers end in the usual time, but nobody has looked at the screen yet.

## Read in the stock firmware

- `0x0203dd14` gives the first pixel's offset for each order (jump table at `0x0206b328`: five entries, for 1 to 5). That is what tells the orders apart.
- `0x0203ddc0` sets the picture's queues up. For orders 4 and 5 it swaps width and height and replaces them by 0 and 3, and the pictures go through the rotation engine first (`0x0203d9ec` → `0x0202dc78`). Why it does not use the compositor's own 4 and 5 is not known.
- `0x020350a8` does the same for an overlay: order 4, rotation engine with its bit 1; else the packer, backwards for order 3.
- `0x0202ed60`, the scaler: both callers ask for 1 to 1. The older note of zoomed views at `0x0202ec94` was wrong: that is the end of the overlay's data routine.

## On the camera

1. First runs: all orders end in 386 to 388 ticks. Enlarging does not end (`a804` = `80800088`, `c80c` = `200`).
2. The rotation engine compared with the CPU: bit 1 clear, no difference. Bit 1 set, two thirds of the time, no colour plane, and 86 bytes of 76800 that differ, the same each time.
3. Enlarging with one thing changed at a time: only `0xc820` = target size makes it end. Then a slower bus, bits 11 and 12 or other ratios play no part, and all sizes tried from 1.03 to 3 times end; reductions to a third or less no longer do.
4. The 86 bytes: all were `ff`, all in the last place of a word, all became `fe`. The packer, which marks its runs with `ff` in that place, explains it.

## Not done

The pages have not been looked at. Until then what the orders, the scaled pictures and the overlays show is inferred.
