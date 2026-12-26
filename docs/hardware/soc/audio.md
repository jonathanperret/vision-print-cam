# Sound

An audio codec (DAC and ADC) for one loudspeaker and one microphone, each with its DMA, 16 bits, one channel. **A sample, both ways, is 16 bits, signed (two's complement, silence is 0), low byte first**, one after the other with nothing between (M: sound computed so plays right, and the microphone's blocks saved as such are right). There is no sound generator: every sound is computed by the CPU into samples. Both work on the camera (M), the loudspeaker at 8, 16 and 32 kHz, the microphone at 16 and 32. They were first studied on other cameras (O).

## Registers of the codec

They are behind `0x915c`: write number << 24, with bit 30 and the value (24 bits) to write; wait until bit 31 is 0; a value read is in `0x9160`.

| Number | Meaning | Known |
|---|---|---|
| 0 | bit 0 on; 7:4 rate | F M |
| 2 | `0x80` at the set-up; `0x10` makes a new volume count | F I |
| 3 | volume, 0 to `7fff` | F M |
| 4 | 7 with each volume | F, ? |
| 10, 11, 12, 13, 14 | `a014`, `0x19814`, `0x19833`, `0x19833`, `0x33` | F, ? |
| 15 | filter: `0x800000` + i << 18 + coefficient, i from 0 to 26; the 27 coefficients are below | F M |

Rates, field 7:4 of register 0 (F): 0 48000, 1 44100, 2 32000, 4 24000, 5 22050, 6 16000, 8 12000, 9 11025, 10 8000. Those of 2, 6 and 10 were measured (O) with the CPU at 144 MHz.

**The rates follow the CPU's clock**: at 96 MHz, where a program started over USB runs, each code gives two thirds of its rate. Measured on another camera at 96 MHz (O): code 6 played about 10667 samples a second in place of 16000, and codes 8, 4 and 0 gave 8003, 16006 and 32012, so those three stand for 8, 16 and 32 kHz there. Rate = the table's x CPU clock / 144 MHz fits both clocks (I: the cause was not looked into, and no other clock was tried). Not checked on this camera at 96 MHz.

## Start

Mask lines 6 and 18; clear bits 9:8 of `0x8848`; `0x884c` 27:24 = `b`; open clock gates 24 and 30; then in this order: `0x886c` set `0158360f`; `0x8870` = `0x124`; `0x886c` set `0158260f`; `0x8870` set `0x24`; `0x886c` clear `c0000200`; `0x8870` set 2, clear `0x200`, set 1; `0x8874` = `0x200`; `0x9140` = `0x10020`;
then the codec's registers: 15, 27 times with the coefficients; 10 = `a014`; 11 = `0x19814`; 12 = `0x19833`; 13 = `0x19833`; 14 = `0x33`; 2 = `0x80`; 0 with bit 0 set; 3 = 0.

The coefficients of the filter, i = 0 first (F: the values the cameras as sold write; M: sound is right with them; what filter they make was not worked out):

```
0034 7f98 c067   0068 7f2d c0cf   00ce 7e54 c19c
0196 7c94 c32d   031a 78d7 c634   0603 704f cc06
0a00 5eda d3ff   11f1 3287 e3e2   19a8 e37a f350
```

**Bit 10 of `0x886c` is also this camera's screen reset output**: do not clear it when sound stops.

## Playing

1. Rate in register 0; volume.
2. Low byte of `0x8874` = `bb`: amplifier on (see below). Clear bit 8 of `0x8870`. `0x9140` = `202c`, `0x914c` = 7.
3. Clean the samples from the cache. `0x9148` = address, `0x9144` = samples / 2 − 1, `0x9158` = samples.
4. `0x914c` = 8: it plays.
5. **The next block** can be given at any time while one plays: write the same three registers. `0x9158` adds up, and reads as the samples left; the DMA goes from one block to the next without a gap (M). It holds one waiting block.
6. At the end bit 2 of `0x9150` is 1; the codec plays 16 more samples. Amplifier off: low byte of `0x8874` = 0.

**The amplifier byte goes with the volume** (F): each time the cameras as sold set the level (codec register 3, 0 to `7fff`) they write the low byte of `0x8874` after it, `bb` for a level above 0 and 0 for level 0; while the codec is set up the whole register is `2bb`. So they never play a level above 0 with the byte at 0, and never a sound with it on at level 0. **Whether the byte at 0 alone silences the loudspeaker was not tried**: it is probably what it is for (I), but no sound was ever played with a level above 0 and the byte at 0.

Blocks of 16 to 32768 samples, a multiple of 16, on a multiple of 32 bytes, work (M); what the block itself needs is not known.

- A block given in the first 32 samples or so gives the running one its length: a burst of noise (M).
- One given in the last 8 may come too late to be joined.

## Recording

In `0x886c` set `0x1000`, then `281f` (the cameras as sold set `2c1f`: its bit 10 is not the microphone's but [this camera's screen reset line](../camera/screen.md#set-up), which that puts high); `0x9100` = `0x174000` for 16 kHz, `0b4000` for 32 kHz (O: `5f4000` for 8 kHz), all three with the CPU at 144 MHz; at 96 MHz `0f4000`, `0x074000` and `1f4000` gave 16, 32 and 8 kHz on another camera (O); `0x9104` = `007c0002`; `0x9110` = `780a0005`; `0x9118` = `0x55500000`; `0x9114` = `0x40000000`; `0x911c` = `0x40003000`; `0x9120` = `0x01007800`; `0x9118` = `5553330f`; bit 1 of `0x9100`.
Give a block; set bit 31 of `0x9114`; wait for its bit 2, which says **the microphone is ready to start** (it says nothing of the block: nothing was recorded yet); acknowledge it, `0x9114` = `0x400`; bit 0 of `0x9100`; `0x9114` = `0x30000`.

**Giving a block**: `0x9108` = address, `0x910c` = samples / 2 − 1; clear bit 3 of `0x9100`, set bit 2, set bit 3.

While it records, bit 1 of `0x9114`: the block is half full, give the next one and acknowledge with `0x200` (keep bits 17:16 as they are). Bit 0: the block is full, acknowledge with `0x100`. If no block was given in time the DMA stops.

Gains: the last digit of `0x9110` and the digits of `0x9118`; four of them, all 5 above (I). The first milliseconds hold a step from the analog part.

Whether both can run at once was not tried.

## Interrupts

Line 6 loudspeaker, line 18 microphone. Both can be left masked if the state is looked at often enough: once per half block (M).

**Sources.** [The loudspeaker](../../../re/soc/audio.md) and [the microphone](../../../re/soc/microphone.md) on the other cameras; [their rates at the two clocks](../../../re/soc/clock.md).
