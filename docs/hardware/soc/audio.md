# Sound

A converter for one loudspeaker and one microphone, each with its DMA, 16 bits, one channel. There is no sound generator: every sound is computed by the CPU into samples. Both work on the camera (M), the loudspeaker at 8, 16 and 32 kHz, the microphone at 16 and 32: [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs),
[microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs), what they share in [mod.rs](../../../rust-sdk/jt5295/src/audio/mod.rs). Stock: `0x0202bab0`–`0x0202c6e0` (F). Studied on other cameras: [soc/audio.md](../../../re/soc/audio.md), [soc/microphone.md](../../../re/soc/microphone.md) (O).

## Registers of the converter

They are behind `0x915c`: write number << 24, with bit 30 and the value (24 bits) to write; wait until bit 31 is 0; a value read is in `0x9160`.

| Number | Meaning | Known |
|---|---|---|
| 0 | bit 0 on; 7:4 rate | F M |
| 2 | `80` at the set-up; `10` makes a new volume count | F I |
| 3 | volume, 0 to `7fff` | F M |
| 4 | 7 with each volume | F, ? |
| 10, 11, 12, 13, 14 | `a014`, `19814`, `19833`, `19833`, `33` | F, ? |
| 15 | filter: `800000` + i << 18 + coefficient, i from 0 to 26 (table at `0x0206a32c`) | F |

Rates, field 7:4 of register 0, from the stock table (`0x0206b2d0`): 0 48000, 1 44100, 2 32000, 4 24000, 5 22050, 6 16000, 8 12000, 9 11025, 10 8000. Those of 2, 6 and 10 were measured (O) with the CPU at 144 MHz.

## Start

Mask lines 6 and 18; clear bits 9:8 of `0x8848`; `0x884c` 27:24 = `b`; open gates 24 and 30; then in this order: `0x886c` set `0158360f`; `0x8870` = `124`; `0x886c` set `0158260f`; `0x8870` set `24`; `0x886c` clear `c0000200`; `0x8870` set 2, clear `200`, set 1; `0x8874` = `200`; `0x9140` = `10020`;
then the converter's registers 15, 10 to 14, 2, 0, 3.

**Bit 10 of `0x886c` is also this camera's screen reset output**: do not clear it when sound stops.

## Playing

1. Rate in register 0; volume.
2. Low byte of `0x8874` = `bb`: amplifier on. Clear bit 8 of `0x8870`. `0x9140` = `202c`, `0x914c` = 7.
3. Clean the samples from the cache. `0x9148` = address, `0x9144` = samples / 2 − 1, `0x9158` = samples.
4. `0x914c` = 8: it plays.
5. **The next block** can be given at any time while one plays: write the same three registers. `0x9158` adds up, and reads as the samples left; the DMA goes from one block to the next without a gap (M). It holds one waiting block.
6. At the end bit 2 of `0x9150` is 1; the converter plays 16 more samples. Amplifier off: low byte of `0x8874` = 0.

Our blocks are 16 to 32768 samples, a multiple of 16, on a multiple of 32 bytes; what the block itself needs is not known.

- A block given in the first 32 samples or so gives the running one its length: a burst of noise (M).
- One given in the last 8 may come too late to be joined.

## Recording

Set `1000`, then `3c1f`, in `0x886c`; `0x9100` = `174000` for 16 kHz, `0b4000` for 32 kHz (O: `5f4000` for 8 kHz); `0x9104` = `007c0002`; `0x9110` = `780a0005`; `0x9118` = `55500000`; `0x9114` = `40000000`; `0x911c` = `40003000`; `0x9120` = `01007800`; `0x9118` = `5553330f`; bit 1 of `0x9100`.
Give a block; set bit 31 of `0x9114`; wait for its bit 2; `0x9114` = `400`; bit 0 of `0x9100`; `0x9114` = `30000`.

**Giving a block**: `0x9108` = address, `0x910c` = samples / 2 − 1; clear bit 3 of `0x9100`, set bit 2, set bit 3.

Bit 1 of `0x9114`: half full, give the next one and acknowledge with `200` (keep bits 17:16 as they are). Bit 0: full, acknowledge with `100`. If no block was given in time the DMA stops.

Gains: the last digit of `0x9110` and the digits of `0x9118`; four of them, all 5 in the stock firmware (I). The first milliseconds hold a step from the analog part.

Whether both can run at once was not tried by us; the stock firmware does not need it.

## Interrupts

Line 6 loudspeaker, line 18 microphone. Our drivers leave both masked and look at the state often enough: once per half block.
