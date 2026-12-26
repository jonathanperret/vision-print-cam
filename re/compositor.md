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

## The 8-bit overlay as a screen mode (2026-12-26)

The question: would DOOM, which draws colour numbers, gain from sending them as an overlay? A new build, photographed again, log: [costs](compositor/camera-2026-12-26-costs.log).

- Pages 6 and 11, with no byte `ff` in the last place of a word: **whole and upright**, landscape and through the rotation engine to 240 bytes a line, with no main picture. A square of colour 255 on page 11 shows its colour, but for every fourth line, which has that of 254.
- Page 12, order 4: the overlay is not turned, as before.
- Whole screens one after the other while the CPU works on the RAM: an overlay takes 1 to 2 % of the CPU's work, NV21 in order 0 takes 3 %, NV21 in order 4 takes 40 %. All last 387 ticks.
- The turn of the bytes: 30 ticks, 32 with the CPU at work, which then gets less than a tenth of its usual work done: count it as 1 ms of the CPU's.
- The palette, 256 words: 16 us. Writing a clean picture back from the cache: 70 us.
- A game's view, 120 x 160 pairs of colour numbers to 320 x 216 dots in the panel's order, by a Rust copy of the loop of DOOM's port (`src/view.rs`), written back from the cache included: about **15.9 ms as NV21, 10.7 ms as an overlay**; the program checks that both are the same picture. (First given here as 5.9 and 0.74: the log's 9685 and 1219 ticks
  for 50 have lost 16384 each, since `time::ticks` must be asked every half second. In the emulator one takes 10.8 ms by its own clock. Corrected in the program, not run again on the camera.)

**DOOM does it since the same day** (`lcd::send_colours_untorn`, `Display::colours_turned`; camera, launched from RAM). Its colours are those of its palette at every dot, not one for
four dots; all 240 columns it draws are shown, not every other one; and a flash of the screen is a new palette, 16 us. Making a picture takes 5.2 ms in place of 8.85, with a loop written
for the cache (the first one, as above, took 7.1). The same recorded game, 55 s of it: 1718 pictures in place of 1430, 31 a second in place of 26.
The overlay is 216 bytes a line there, as wide as the view: every transfer ends as usual, and what is in memory is right; **nobody has looked at that width on the screen yet**.
One colour number is lost, 255, in every fourth row: the nearest colour stands for it.

## Not done

How the scaler is turned on. The options of an overlay.
