# Keys

Seven keys on one wire (a resistor ladder): ADC channel 3. Each key connects its own resistor to ground, against one to the supply (M: all pairs measured). There is no interrupt from a key: read the value every 5 ms or so. How to read a channel:
[soc/adc.md](../soc/adc.md). The wire needs no set-up of a pin.

## Values

| Key | Place | Read (mean, range) | Take as |
|---|---|---|---|
| none | | 1022.8, 1022–1023 | |
| DOWN | left | 913.8, 911–916 | 921 |
| PRINT | right | 787.0, 785–792 | 791 |
| M | right | 705.0, 703–708 | 712 |
| BACK | right | 513.8, 511–516 | 514 |
| SHUTTER | on top | 254.3, 251–258; 240 on another day | 255 |
| UP | left | 131.4, 130–133 | 132 |
| POWER | left | 6 | 15 |

**To tell one key**: it is the key whose "take as" value is within 29 of the reading, once the reading has named the same key for 20 ms (F for the values and the 29, which are those of the cameras as sold; M: they tell every key on the cameras tried, the 240 of SHUTTER included).

## Example

Which key a reading is. It takes as given r0 = 0 and, in r5, a reading of ADC channel 3 ([the example of soc/adc.md](../soc/adc.md#example)). It leaves in r6: 0 DOWN, 1 PRINT, 2 M, 3 BACK, 4 SHUTTER, 5 UP, 6 POWER, 7 none.

```
    l.movhi r7, hi(take_as)
    l.ori   r7, r7, lo(take_as)
    l.addi  r6, r0, 0
1:  l.lwz   r3, 0(r7)               # the key's "take as" value
    l.sub   r3, r5, r3
    l.addi  r3, r3, 29              # within 29 of it: 0 to 58 now
    l.sfleui r3, 58
    l.bf    2f                      # this key
    l.addi  r7, r7, 4
    l.addi  r6, r6, 1
    l.sfnei r6, 7
    l.bf    1b
2:  l.j     decided
take_as:
    .word   921, 791, 712, 514, 255, 132, 15
decided:                            # act on it once 5 readings 5 ms apart have named the same key
```

Run in an emulator of this camera, after the reading of the ADC's example: 7 with no key held, 2
with M, 4 with SHUTTER, 6 with POWER.
**Run on the camera** the same way, with M held: 2, five times in a row, from a reading of 704.

## Several at once

    v = 1023 / (1 + sum(1023 / v_i - 1))        for the keys i that are held

It fits within 1.5 counts for all 15 pairs and 3 triples tried (M).

| | SHUTTER | BACK | M | PRINT | DOWN |
|---|---|---|---|---|---|
| **UP** | 94 | 116 | 124 | 127 | 129 |
| **SHUTTER** | | 203 | 228 | 236 | 247 |
| **BACK** | | | 418 | 446 | 484 |
| **M** | | | | 584 | 651 |
| **PRINT** | | | | | 720 |

- DOWN, BACK, M and PRINT are told apart alone and by two.
- UP hides most of what M, PRINT and DOWN add; SHUTTER leaves only a small margin.
- **POWER hides all others.**
- With the one-key table, PRINT + DOWN looks like M. A program that lets keys be held together needs the table of pairs above, or the formula with the values read on its own camera: they differ by a few counts from one camera and one day to another.

## Traps

- POWER held is also the way off, so a program should not use it for play. It is still down when a program starts by it: wait until it is let go once.
- The value moves through others while a key goes down: never act on one reading.
- PB1 is made an input where the keys are set up in the cameras as sold, for a reason not known (F); the keys read right without it (M).

**Sources.** [The key ladder, all measurements](../../../re/keys/README.md).
