# Peripherals that move data

None of this is needed to use the camera; it may save the CPU work. The DMA copy channels, the rotation engine and the run-length encoder (RLE) were tried (M where said); the rest was only read in code (F).

## DMA copy

Memory-to-memory DMA. Three equal channels, at `0x8900`, `DMA1_CON` (`0x8910`) and `DMA2_CON` (`0x8920`); the ROM uses them too. Channel n:

1. Control, `DMA0_CON` (`0x8900`) + `0x10` x n (so `DMA0_CON`, `DMA1_CON` (`0x8910`), `DMA2_CON` (`0x8920`)) = 8: acknowledge; then 1: on.
2. Control + `4` = source, control + `8` = destination.
3. Control + `c` = bytes − 1: it goes.
4. Wait for bit 1 of the control.

Clock gates 4 and 8 of `CLK_GAT0` (`0x8840`) must both be open: with either closed a copy by channel
0 does not end (M; the other two were not tried). A program finds them open unless something closed
them.

Clean the source from the data cache first and invalidate the destination after. **They cannot read the BootROM** (M). Speed against a loop of loads and stores, alignment
and the longest length are unknown. There is no fill mode that we know of.

### Example: a DMA copy

4096 bytes from `0x02100000` to `0x02200000` on channel 0. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, the data cache on.

```
    wr      DCACHE_LEN, 255         # the source's 256 cache lines written back,
    wr      DCACHE_WBADR, 0x02100000
    wr      DCACHE_LEN, 255         # the destination's invalidated
    wr      DCACHE_WBINVADR, 0x02200000
    wr      DMA0_CON, DMA0_CON_ACK  # 1: acknowledge, then on
    wr      DMA0_CON, DMA0_CON_EN
    wr      DMA0_SADR, 0x02100000   # 2: source, destination
    wr      DMA0_DADR, 0x02200000
    wr      DMA0_LEN, 4096 - 1      # 3: it goes
1:  l.mfspr r3, r0, DMA0_CON        # 4: wait for bit 1
    l.andi  r3, r3, DMA0_CON_DONE
    l.sfeqi r3, 0
    l.bf    1b
    wr      DCACHE_LEN, 255         # the destination invalidated again before the CPU looks
    wr      DCACHE_WBINVADR, 0x02200000
```

Run in an emulator of this camera, which keeps count of what the caches hold: the CPU then read at
the destination the 4096 bytes it had stored at the source; without the first two lines the copy was
of what the RAM held before.
**Run on the camera**: the same, both ways.

## Rotation engine

`0x898c`–`0x89a8`, line 23. **Turns a picture by a quarter to the left**, always that way: the last column of the source becomes the first line of the result (M, every byte compared; sent to the panel, whole and upright). It is what the screen wants: a landscape picture comes out in the
[panel's own order](display.md#tearing-or-when-to-send).

1. Clock gate `CLK_GAT1` (`0x8844`) bit 2 open; bit 3 of `RST_CON0` (`0x8880`) cleared, then set (works, M; the cameras as sold use the engine without it, F: [clocks-power.md](clocks-power.md#resets)). `ROT_CON` (`0x898c`) = 1, bit 2 to interrupt; **bit 1: one plane of bytes only**, as an overlay (M). `ROT_PND` (`0x89a8`) = 1.
2. `ROT_SIZE` (`0x89a0`) = (h − 1) << 16, w − 1 of the source; both even.
3. Source planes in `ROT_SYADR` (`0x8990`), `ROT_SUVADR` (`0x8994`), multiples of 64; destination in `ROT_DYADR` (`0x8998`), `ROT_DUVADR` (`0x899c`), multiples of 32. Clean the source from the data cache before, invalidate the destination after.
4. `ROT_STRIDE` (`0x89a4`) = bytes from line to line (the stride), divided by 4: destination << 16, source.
5. Bit 31 of `ROT_CON`: it goes. Bit 0 of `ROT_PND`: done; write 1 back.

| 320 x 240, to 256 bytes a line | Ticks of 1/32768 s | Known |
|---|---|---|
| NV21 | 44 (**1.34 ms**) | M |
| one plane of bytes | 30 (0.92 ms) | M |
| one plane of bytes, to 240 bytes a line | 30; 32 with the CPU at work on the RAM meanwhile, which gets less than a tenth of its usual work done | M |
| NV21, while the compositor (display layers) sends a picture | 46, and the picture takes no longer | M |

**With bit 1 a byte `ff` becomes `fe` in the last place of a word of the result** (M: all the 86 bytes that differed), so that it is not taken for the mark of a packed run ([below](#run-length-encoder-at-0xd000)). An overlay has no register for a line's length and must fit the screen, so for one the destination has 240 bytes a line: whole and upright (M). With 256 it came out in
slanting stripes (M). So of the 256 colours only 255 is touched, and only in every fourth line of the landscape picture, where 254 shows instead (M): give 254 and 255 the same colour, or do without 255. To turn the other way, turn, then send with the
compositor's order 3 (F).

### Example: a picture turned

An NV21 picture of 320 x 240 at `0x02100000`, 320 bytes a line, turned to 240 x 320 at `0x02200000`, 256 bytes a line. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, the data cache on.

```
    .equ    SOURCE, 0x02100000              # 320 x 240 of brightness, then 320 x 120 of colour
    .equ    RESULT, 0x02200000              # 256 x 320, then 256 x 160
#   here: the source written back from the data cache, the result's lines invalidated (cpu.md)
    clrb    CLK_GAT1, CLK_GAT1_ROT          # 1: clock gate, bit 2
    clrb    RST_CON0, RST_CON0_ROT          #    bit 3 cleared, then set
    wait    1
    setb    RST_CON0, RST_CON0_ROT
    wait    1
    wr      ROT_CON, ROT_CON_EN
    wr      ROT_PND, ROT_PND_DONE
    wr      ROT_SIZE, (240 - 1) << 16 | (320 - 1)   # 2
    wr      ROT_SYADR, SOURCE               # 3
    wr      ROT_SUVADR, SOURCE + 320 * 240
    wr      ROT_DYADR, RESULT
    wr      ROT_DUVADR, RESULT + 256 * 320
    wr      ROT_STRIDE, (256 / 4) << 16 | (320 / 4) # 4
    setb    ROT_CON, ROT_CON_START          # 5: it goes
1:  l.mfspr r3, r0, ROT_PND                 #    wait for bit 0
    l.andi  r3, r3, ROT_PND_DONE
    l.sfeqi r3, 0
    l.bf    1b
    wr      ROT_PND, ROT_PND_DONE
#   here: the result's lines invalidated again
```

Run in an emulator of this camera, whose engine does what was measured on the camera: the result
held the picture turned a quarter to the left, the source's last column as its first line, every
byte.
**Run on the camera**: the same, every byte.

## Peripheral at `0x8980`

Three registers: control `SPR_8980` (`0x8980`) (0 on, 1, 2), two coordinates in `SPR_8984` (`0x8984`), a size or second place in `SPR_8988` (`0x8988`). Code for the sensor input's errors touches it, so it goes with the picture that comes in (F). The time stamp or a mark? Unknown (?).

## Run-length encoder at `0xd000`

Line 27. **It packs runs of equal bytes**, for the overlays of the screen (the format M):

- a word whose last byte is `ff` is a run: length − 1 in the first two bytes, the value in the third. 1024 times `f9` give `ff 03 f9 ff`.
- any other word is four pixels as they are.

Runs were seen from 20 bytes on; a single word of four equal bytes stays as it is. Data that ends a word with `ff` comes out unchanged, and the compositor reads it as a run (seen).

1. Clock gate `CLK_GAT1` (`0x8844`) bit 1 open. `RLE_CON` (`0xd018`) = 1; bit 4: read backwards, which turns a picture by a half (F: the cameras as sold use it so for an overlay shown upside down; **not tried on a camera**: whether the four bytes of each word also change places, as a half turn of pixels of one byte needs, is inferred from that use, I); bits 12 and 13 changed nothing in what it was given (M).
2. `RLE_SADR` (`0xd000`) = address of the first word of the source, or of the **last** one to read backwards; `RLE_SLEN` (`0xd004`) = words, `RLE_DADR` (`0xd008`) = destination, `RLE_DLEN` (`0xd010`) = room, in words.
3. `RLE_PND` (`0xd014`) = 3: acknowledge. Bit 1 of `RLE_CON`: it goes.
4. Wait for bit 0 or 1 of `RLE_PND`, then for bit 1 of `RLE_CON` to go back to 0. Bit 1 of `RLE_PND` is a failure (F). `RLE_DCNT` (`0xd00c`) = words written.

1024 and 4032 bytes took 1 and 2 ticks of 1/32768 s (M).

### Example

1024 bytes at `0x02100000` packed to `0x02200000`. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, the data cache on.

```
#   here: the source written back from the data cache, the destination's lines invalidated (cpu.md)
    clrb    CLK_GAT1, CLK_GAT1_RLE  # 1: clock gate, bit 1
    wr      RLE_CON, RLE_CON_EN
    wr      RLE_SADR, 0x02100000    # 2: the source, 256 words of it,
    wr      RLE_SLEN, 256
    wr      RLE_DADR, 0x02200000    #    the destination, with room for 256 words
    wr      RLE_DLEN, 256
    wr      RLE_PND, RLE_PND_DONE | RLE_PND_FAIL # 3: acknowledge; then it goes
    setb    RLE_CON, RLE_CON_START
1:  l.mfspr r5, r0, RLE_PND         # 4: wait for bit 0 or 1; bit 1 is a failure
    l.andi  r5, r5, RLE_PND_DONE | RLE_PND_FAIL
    l.sfeqi r5, 0
    l.bf    1b
2:  l.mfspr r3, r0, RLE_CON         #    then for bit 1 here to be 0 again
    l.andi  r3, r3, RLE_CON_START
    l.sfnei r3, 0
    l.bf    2b
    l.mfspr r6, r0, RLE_DCNT        #    words written, to r6
#   here: the destination's lines invalidated again
```

Run in an emulator of this camera, whose encoder does what was measured on the camera: 1024 bytes
`f9` came out as one word, `ff 03 f9 ff`, with r6 = 1 and bit 0 in r5.
**Run on the camera**: the same.

## Second SPI

`0x9010`–`0x9020`; the BootROM can load a program through it, on other pins ([boot.md](boot.md#the-roms-sources)).

- `SPI1_CON` (`0x9010`): 0 on, 2 and 4 the mode, 5 receive, 7 done. Set up with mode << 4 | 5.
- `SPI1_DATA` (`0x9014`) data; `SPI1_BAUD` (`0x9018`) divider, CPU clock / (2 f) − 1; `SPI1_DMAADR` (`0x9020`) address, `SPI1_DMALEN` (`0x901c`) words − 1, starts a DMA.

No device on this camera is known to be on it.

## Parallel output

`0x9024`–`0x903c`, line 26; pins PC5–PC10 with PE1–PE4, or PD4–PD13. Control, a value, a divider, and a DMA by words that starts when `PAR_DMALEN` (`0x9038`) is written; bit 0 of `PAR_PND` (`0x9030`) done. It looks like a bus for a screen with a memory of its own. Not tried. On this camera
the pins are those of the screen and of the sensors.

## Order of access to the RAM

`0x92a4`–`0x92e0` give each of a dozen users of the PSRAM a priority and a limit, what is usually called bus arbitration (F, I). Which is which is not worked out. Everything on these pages that was measured was measured with the values of [registers.md](registers.md#order-of-access-to-the-psram-0x92800x92e0) in them; what they hold after a reset, and whether a program must write them, is not known.

**Sources.** [What the compositor, the rotation engine and the run-length encoder were seen to do](../../../re/compositor.md); [the ROM against the DMA copy channels](../../../re/bootrom-hidden.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
