# ADC

One converter of 10 bits, 0 to 1023, for all channels. Works on the camera as described (M).

| Register | Meaning |
|---|---|
| `ADC_CON` (`0x9170`) | 3:0 channel; 4 on; 6 busy (read); 7 start: a conversion begins when it goes from 0 to 1; 11:8 and 12: with bit 12 set, the channel becomes the one in 11:8 when the conversion ends (M). Bit 5 can be written, use unknown; 13 to 31 read 0 (M) |
| `ADC_BAUD` (`0x9174`) | divider, 7 bits: CPU clock / (2 f) − 1. For 1 MHz: 71 at 144 MHz, 47 at 96 MHz (96 / 2 − 1). Reads 0 |
| `ADC_DATA` (`0x9178`) | result, 9:0 |
| `CLK_GAT0` (`0x8840`) bit 29 | clock gate, 0 to use it |
| `PWR_CON0` (`0x8868`) bit 15 | the reference that channel 11 measures. Without it channel 11 reads about 620 in place of 246 (M) |

| Channel | On this camera |
|---|---|
| 1 | PA6, thermistor of the print head |
| 3 | the seven keys |
| 9 | battery, through a divider of 2 that bit 5 of PMIC register `0x54` connects |
| 11 | internal reference |
| others | not looked at |

**One reading**

1. Clear bit 29 of `CLK_GAT0` (`0x8840`).
2. `ADC_CON` (`0x9170`) = `0x10` + channel; `ADC_BAUD` (`0x9174`) = 71 with the CPU at 144 MHz, 47 at 96 MHz (M with 71 at 144 MHz; I for 47, by the formula).
3. After a change of channel wait **14 us or more** before the start (M: readings are right with 14 us; the shortest wait that works was not looked for, and for the keys alone less did, below).
4. Set bit 7 of `ADC_CON`. Wait while bit 6 is 1; it goes up a few instructions after the start, so do not look at once.
5. Read `ADC_DATA` (`0x9178`).

One reading after the other on the same channel took 4.0 us each (divider 71, CPU at 144 MHz, as all the times here); a reading with a wait of 14 us for the input to settle took 25 us, so **that conversion takes about 11.5 us** and not 4 (M, I).
Why readings in a row are shorter is not known, nor whether the divider changes the length.
The bits are decided one after the other while the input goes on moving: a key that changes during a conversion gives 896, 960, 511, 767 and the like (I, from a log of the keys). That wait can be shorter for the keys: channel 3 after channel 9 read
right with 5 looks at the register in place of 200, and wrong with none (M). Give the wait for bit 6 an end: 5 ms is ample.

## Example

One reading of channel 3, the keys, to r5. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.

```
    clrb    CLK_GAT0, CLK_GAT0_ADC  # 1: clock gate 29
    wr      ADC_CON, ADC_CON_EN | 3 # 2: on, channel 3; bit 7 is 0 again for the start
    wr      ADC_BAUD, 71            #    divider: 144,000,000 / (2 x 1,000,000) - 1
    l.addi  r4, r0, 350             # 3: 14 us or more: 350 turns of 6 cycles
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    setb    ADC_CON, ADC_CON_START  # 4: start
    l.nop                           #    bit 6 goes up a few instructions later
    l.nop
    l.nop
    l.nop
    li      r4, 100000              #    an end to the wait: 100000 looks are 5 ms or more
2:  l.mfspr r3, r0, ADC_CON
    l.andi  r3, r3, ADC_CON_BUSY    #    bit 6: busy
    l.sfeqi r3, 0
    l.bf    3f
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    2b
3:  l.mfspr r5, r0, ADC_DATA        # 5: the result
    l.andi  r5, r5, 0x3ff
```

Run in an emulator of this camera: r5 was 1023 with no key held and 705 with M held.
**Run on the camera** with no key held: 1023.

**No interrupt and no free running found** (M). Each unknown bit of `ADC_CON` (`0x9170`) (5, 8 to 31) and of `ADC_BAUD` (`0x9174`) (7 to 31) was set, alone and all at once, and a conversion done with every interrupt line looked at
in turn: none followed it, and one start gave one conversion (for bits 5 and 8 only line 12 was looked at). An interrupt that needs a register outside this peripheral is not ruled out. The full scale is probably the supply of the keys' resistors, since no key reads 1023 (I).

Whoever changes the channel while another reading runs spoils it: one owner at a time.

**Sources.** [The keys' readings while they settle](../../../re/keys/settling.csv) and [the key ladder](../../../re/keys/README.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
