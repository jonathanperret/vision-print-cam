# Sound

An audio codec (DAC and ADC) for one loudspeaker and one microphone, each with its DMA, 16 bits, one channel. **A sample, both ways, is 16 bits, signed (two's complement, silence is 0), low byte first**, one after the other with nothing between (M: sound computed so plays right, and the microphone's blocks saved as such are right). There is no sound generator: every sound is computed by the CPU into samples. Both work on the camera (M), the loudspeaker at 8, 16 and 32 kHz, the microphone at 16 and 32.

## Registers of the codec

They are behind `CODEC_CMD` (`0x915c`): write number << 24, with bit 30 and the value (24 bits) to write; wait until bit 31 is 0; a value read is in `CODEC_RDATA` (`0x9160`).

| Number | Meaning | Known |
|---|---|---|
| 0 | bit 0 on; 7:4 rate | F M |
| 2 | `0x80` at the set-up; `0x10` makes a new volume count | F I |
| 3 | volume, 0 to `7fff` | F M |
| 4 | 7 with each volume | F, ? |
| 10, 11, 12, 13, 14 | `a014`, `0x19814`, `0x19833`, `0x19833`, `0x33`. Each set to 0 while a tone of 1 kHz played changed neither its loudness nor its harmonics (M); what they are for is not known | F, ? |
| 15 | filter: `0x800000` + i << 18 + coefficient, i from 0 to 26; the 27 coefficients are below | F M |

Rates, field 7:4 of register 0 (F): 0 48000, 1 44100, 2 32000, 4 24000, 5 22050, 6 16000, 8 12000, 9 11025, 10 8000. All nine measured (M) with the CPU at 144 MHz.

**The rates follow the CPU's clock**: at 96 MHz, where a program started over USB runs, each code gives two thirds of its rate. Measured there for all nine (M): code 6 gave 10670 samples a second in place of 16000, and codes 8, 4 and 0 gave 8002, 16006 and 32013, so those three stand for 8, 16 and 32 kHz. Rate = the table's x CPU clock / 144 MHz fits both clocks (M). At 192 MHz with `CLK_CON1` (`0x884c`) 27:24 = `f` in place of `b`, code 6 gave 16000 a second (M): the field divides twice the CPU's clock, by itself + 1.

## Start

Mask lines 6 and 18; clear bits 9:8 of `CLK_CON0` (`0x8848`); `CLK_CON1` (`0x884c`) 27:24 = `b`; open clock gates 24 and 30; then in this order: `PWR_CON1` (`0x886c`) set `0158360f`; `PWR_CON2` (`0x8870`) = `0x124`; `PWR_CON1` set `0158260f`; `PWR_CON2` set `0x24`; `PWR_CON1` clear `c0000200`; `PWR_CON2` set 2, clear `0x200`, set 1; `PWR_CON3` (`0x8874`) = `0x200`; `SPK_CON` (`0x9140`) = `0x10020`;
then the codec's registers: 15, 27 times with the coefficients; 10 = `a014`; 11 = `0x19814`; 12 = `0x19833`; 13 = `0x19833`; 14 = `0x33`; 2 = `0x80`; 0 with bit 0 set; 3 = 0.

The coefficients of the filter, i = 0 first (F: the values the cameras as sold write; M: sound is right with them; what filter they make was not worked out):

```
0034 7f98 c067   0068 7f2d c0cf   00ce 7e54 c19c
0196 7c94 c32d   031a 78d7 c634   0603 704f cc06
0a00 5eda d3ff   11f1 3287 e3e2   19a8 e37a f350
```

**Bit 10 of `PWR_CON1` (`0x886c`) is also this camera's screen reset output**: do not clear it when sound stops.

### Example: the start

It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it. The routine `codec_write` and the macro `codec` serve the example of playing too.

```
    .macro  codec number, value             # a register of the codec = value
    li      r3, (\number) << 24 | (\value)
    l.jal   codec_write
    .endm
    clrb    PIC_IE, PIC_IE_SPK | PIC_IE_MIC # lines 6 and 18 masked
    clrb    CLK_CON0, CLK_CON0_AUD
    field   CLK_CON1, CLK_CON1_AUDDIV, 0x0b000000 # bits 27:24 = b
    clrb    CLK_GAT0, CLK_GAT0_AUD0 | CLK_GAT0_AUD1 # clock gates 24 and 30
    setb    PWR_CON1, 0x0158360f
    wr      PWR_CON2, 0x124
    setb    PWR_CON1, 0x0158260f
    setb    PWR_CON2, 0x24
    clrb    PWR_CON1, 0xc0000200
    setb    PWR_CON2, 2
    clrb    PWR_CON2, 0x200
    setb    PWR_CON2, 1
    wr      PWR_CON3, PWR_CON3_AUD
    wr      SPK_CON, SPK_CON_IDLE
    la      r7, coefficients                # register 15, 27 times: 0x800000 + i << 18 + coefficient
    l.addi  r8, r0, 0
1:  l.lwz   r3, 0(r7)
    l.slli  r4, r8, 18
    l.or    r3, r3, r4
    li      r4, 15 << 24 | 0x800000
    l.or    r3, r3, r4
    l.jal   codec_write
    l.addi  r7, r7, 4
    l.addi  r8, r8, 1
    l.sfnei r8, 27
    l.bf    1b
    codec   10, 0xa014
    codec   11, 0x19814
    codec   12, 0x19833
    codec   13, 0x19833
    codec   14, 0x33
    codec   2, 0x80
    codec   0, 1
    codec   3, 0
    l.j     sound_started

codec_write:                                # r3: number << 24 | value
    l.movhi r4, 0x4000                      # bit 30: write
    l.or    r3, r3, r4
    l.mtspr r0, r3, CODEC_CMD
2:  l.mfspr r3, r0, CODEC_CMD               # until bit 31 is 0
    l.sfltsi r3, 0
    l.bf    2b
    l.jr    r9
coefficients:
    .word   0x0034, 0x7f98, 0xc067,  0x0068, 0x7f2d, 0xc0cf,  0x00ce, 0x7e54, 0xc19c
    .word   0x0196, 0x7c94, 0xc32d,  0x031a, 0x78d7, 0xc634,  0x0603, 0x704f, 0xcc06
    .word   0x0a00, 0x5eda, 0xd3ff,  0x11f1, 0x3287, 0xe3e2,  0x19a8, 0xe37a, 0xf350
sound_started:
```

Run in an emulator of this camera, before the example of playing below, which gave sound after it;
the emulator checks of all this the clock gates and that the 27 coefficients are not all 0.
**Run on the camera**, before the examples of playing and recording.

## Playing

1. Rate in register 0; volume.
2. Low byte of `PWR_CON3` (`0x8874`) = `bb`: amplifier on (see below). Clear bit 8 of `PWR_CON2` (`0x8870`). `SPK_CON` (`0x9140`) = `202c`, `SPK_CMD` (`0x914c`) = 7.
3. Clean the samples from the cache. `SPK_ADR` (`0x9148`) = address, `SPK_LEN` (`0x9144`) = samples / 2 − 1, `SPK_CNT` (`0x9158`) = samples.
4. `SPK_CMD` = 8: it plays.
5. **The next block** can be given at any time while one plays: write the same three registers. `SPK_CNT` adds up, and reads as the samples left; the DMA goes from one block to the next without a gap (M). It holds one waiting block.
6. At the end bit 2 of `SPK_STA` (`0x9150`) is 1; the codec plays 16 more samples. Amplifier off: low byte of `PWR_CON3` = 0.

**A volume** is four writes to the codec, in this order: register 2 = `0x10`, 3 = the level, 4 = 7, 2 = `0x10` again; then the amplifier byte (F).

**The amplifier byte goes with the volume** (F): each time the cameras as sold set the level (codec register 3, 0 to `7fff`) they write the low byte of `PWR_CON3` (`0x8874`) after it, `bb` for a level above 0 and 0 for level 0; while the codec is set up the whole register is `2bb`. So they never play a level above 0 with the byte at 0, and never a sound with it on at level 0. **The byte at 0
alone silences the loudspeaker** (M: a tone at level `0x4000`, recorded by the camera's microphone,
fell to the noise of the room).

**The first half second is quieter** (M): tones of 200 ms, one every 250 ms, came out of the
loudspeaker at about 0.6, 0.85 and 0.98 of the loudness that all the later ones had, with the level
unchanged. Whether the loudspeaker's side or the microphone's rises so was not told apart.

### Example: a block played

One second of sound: 16000 samples at `0x02100000`, at 16 kHz. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it (the rate follows it), and [the start above](#example-the-start) done, with its macro `codec`.

```
    codec   0, 6 << 4 | 1                   # 1: rate code 6, 16000 a second; bit 0 on
    codec   2, 0x10                         #    the volume: half of the register's range
    codec   3, 0x4000
    codec   4, 7
    codec   2, 0x10
    field   PWR_CON3, PWR_CON3_AMP, PWR_CON3_AMP_ON # 2: the amplifier on
    clrb    PWR_CON2, 0x100
    wr      SPK_CON, SPK_CON_PLAY
    wr      SPK_CMD, SPK_CMD_STOP
#   3: here: the samples written back from the data cache (cpu.md)
    wr      SPK_ADR, 0x02100000
    wr      SPK_LEN, 16000 / 2 - 1
    wr      SPK_CNT, 16000
    wr      SPK_CMD, SPK_CMD_START          # 4: it plays
#   5: the next block can be given now, with the same three registers
1:  wait    1                               # 6: until bit 2 of SPK_STA; the wait feeds the watchdog
    l.mfspr r3, r0, SPK_STA
    l.andi  r3, r3, SPK_STA_EMPTY
    l.sfeqi r3, 0
    l.bf    1b
    wait    1                               #    16 more samples
    field   PWR_CON3, PWR_CON3_AMP, 0       #    the amplifier off
```

Run in an emulator of this camera: the sound it wrote to a file was the second of 500 Hz that had
been stored as samples, at 16000 samples a second, and bit 2 of `SPK_STA` (`0x9150`) came 1.000 s
after the start.
**Run on the camera**: one steady tone of a second was heard, quiet at this volume and with samples
of 12000 at most.

Blocks of 16 to 32768 samples, a multiple of 16, on a multiple of 32 bytes, work (M); what the block itself needs is not known.

- A block given in the first 32 samples or so gives the running one its length: a burst of noise (M).
- One given in the last 8 may come too late to be joined.

## Recording

In `PWR_CON1` (`0x886c`) set `0x1000`, then `281f` (the cameras as sold set `2c1f`: its bit 10 is not the microphone's but [this camera's screen reset line](../camera/screen.md#set-up), which that puts high); `MIC_CON` (`0x9100`) = `0x174000` for 16 kHz, `0b4000` for 32 kHz and `5f4000` for 8 kHz, all three with the CPU at 144 MHz; at 96 MHz `0f4000`, `0x074000` and `1f4000` give 16, 32 and 8 kHz (M, all six); `MIC_04` (`0x9104`) = `007c0002`; `MIC_GAIN0` (`0x9110`) = `780a0005`; `MIC_GAIN1` (`0x9118`) = `0x55500000`; `MIC_STA` (`0x9114`) = `0x40000000`; `MIC_1C` (`0x911c`) = `0x40003000`; `MIC_20` (`0x9120`) = `0x01007800`; `MIC_GAIN1` = `5553330f`; bit 1 of `MIC_CON`.
Give a block; set bit 31 of `MIC_STA`; wait for its bit 2, which says **the microphone is ready to start** (it says nothing of the block: nothing was recorded yet); acknowledge it, `MIC_STA` = `0x400`; bit 0 of `MIC_CON`; `MIC_STA` = `0x30000`.

**Giving a block**: `MIC_ADR` (`0x9108`) = address, `MIC_LEN` (`0x910c`) = samples / 2 − 1; clear bit 3 of `MIC_CON` (`0x9100`), set bit 2, set bit 3.

While it records, bit 1 of `MIC_STA` (`0x9114`): the block is half full, give the next one and acknowledge with `0x200` (keep bits 17:16 as they are). Bit 0: the block is full, acknowledge with `0x100`. If no block was given in time the DMA stops.

Gains: the last digit of `MIC_GAIN0` (`0x9110`) and the digits of `MIC_GAIN1` (`0x9118`); four of them, all 5 above (I). The first milliseconds hold a step from the analog part.

**Both run at once** (M): the microphone recorded 5.8 s without a break while the loudspeaker played
tones, and the tones are in the recording.

### Example: a block recorded

4096 samples at 16 kHz to `0x02100000`, a quarter of a second. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it (the rate follows it), and [the start above](#example-the-start) done.

```
    setb    PWR_CON1, 0x1000
    setb    PWR_CON1, 0x281f
    wr      MIC_CON, 0x174000       # 16 kHz at 144 MHz
    wr      MIC_04, 0x007c0002
    wr      MIC_GAIN0, 0x780a0005
    wr      MIC_GAIN1, 0x55500000
    wr      MIC_STA, 0x40000000
    wr      MIC_1C, 0x40003000
    wr      MIC_20, 0x01007800
    wr      MIC_GAIN1, 0x5553330f
    setb    MIC_CON, MIC_CON_ANA
#   here: the block's cache lines invalidated (cpu.md)
    wr      MIC_ADR, 0x02100000     # a block given
    wr      MIC_LEN, 4096 / 2 - 1
    clrb    MIC_CON, 8
    setb    MIC_CON, 4
    setb    MIC_CON, 8
    setb    MIC_STA, 0x80000000
1:  l.mfspr r3, r0, MIC_STA         # wait for bit 2: ready to start. Give this wait an end
    l.andi  r3, r3, MIC_STA_READY
    l.sfeqi r3, 0
    l.bf    1b
    wr      MIC_STA, MIC_STA_CLRREADY # acknowledge it
    setb    MIC_CON, MIC_CON_REC    # it records
    wr      MIC_STA, 0x30000
2:  wait    1                       # until bit 0: the block is full; the wait feeds the watchdog.
    l.mfspr r3, r0, MIC_STA         # (bit 1, half full, is the moment to give the next block)
    l.andi  r3, r3, MIC_STA_FULL
    l.sfeqi r3, 0
    l.bf    2b
    wr      MIC_STA, 0x30100        # acknowledge, bits 17:16 kept
#   here: the block's cache lines invalidated again, before the CPU reads the samples
```

Run in an emulator of this camera, whose microphone gives a wave of its author's: the block was full
0.256 s after the start and held that wave, 4096 samples.
**Run on the camera**: the block was full in time and held the sounds of the room, samples from
-8019 to 7520.

## Interrupts

Line 6 loudspeaker, line 18 microphone. Both can be left masked if the state is looked at often enough: once per half block (M).

**Sources.** [The loudspeaker](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/audio.md) and [the microphone](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/microphone.md) on the other cameras; [their rates at the two clocks](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/clock.md), all by [matu6968](https://github.com/matu6968/appotech-sdk).
