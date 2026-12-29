# Printer

A thermal print head of **384 dots** and a stepper motor, both driven by the program pin by pin: no peripheral of the chip helps. What is described here prints photos and text on the camera (M); the numbers are those
of the cameras as sold (F).

**Read [what must not be done](board.md#what-must-not-be-done) first.** An error here can burn dots.

## Pins

| Pin | What | At rest |
|---|---|---|
| PB6 | supply of the head (and of the paper sensor): 1 on | output, low |
| PA9 | strobe: **1 heats** the dots that are latched | output, low |
| PB5 | latch: a low pulse takes over what was shifted in | output, high |
| PD13, PD15 | clock, data (1 heats) of the shift register | the I2C's |
| PD0, PE10, PA3, PE11 | motor phases, 1 = current | outputs, low |
| PA7 | paper: 0 there, 1 none. Valid only with PB6 on | |
| PA6 | thermistor, ADC channel 1: **lower is hotter** | |

**Once, at the program's start**, in this order, each as a [pin of the program's](../soc/gpio.md#registers-of-a-bank) with its level written before its direction: PA9 low; PB6 low; PB5 high; PD0, PE10, PA3, PE11 low. PA9 comes
first whatever else the program does.

**Which dot is where** (M, from a printed text): hold the strip with the line printed first at the top. Dot 383 is then at the left edge and **dot 0 at the right**. A picture whose first line is to be read at the
top and whose left is to be at the left therefore puts its leftmost column in dot 383, which is also the first bit shifted in.

## A job

1. PA9 low, an output. The I2C off: bits 2:0 of `PMUX_CON2` (`0x8348`) = 0, bit 7 of `I2C0_CON` (`0x9094`) = 0.
2. PA7 a plain input without pulls (if the UART had it: bits 9:5 of `PMUX_CON0` (`0x8340`) = 0, its bit in `GPIOA_FEN` (`0x8100`) cleared). PA6 an input with pull-up.
3. Interrupts off. **PB6 high.**
4. Wait 83 us. PD15, then PD13: plain outputs, low. Wait 833 us.
5. Read PA7: 1 is no paper, stop. Read the thermistor (ADC channel 1): 404 or less is too hot, stop; a value outside 51 to 999 is no thermistor at all, stop.
6. Motor phases all 0; wait 840 us.
7. For each line, the two half-lines and their passes, as below. After each half-line feed the watchdog and read PA7 again.
8. Feed, to bring the last line out: for each line of feed, four half-steps 2.1 ms apart, then 5 ms. 80 lines bring the print past the edge where the paper is torn.
9. **PA9 low, motor phases 0, PB6 low, in this order.** Then PD13, PD15, PA6, PA7 and the I2C back as they were ([soc/i2c.md](../soc/i2c.md)).

Every way out of the job, an error included, goes through step 9. Give the whole job a limit in time as well.

## A line

Grey is made by passes. The dots are heated in two half-lines, the even ones, then the odd ones, so that half as many draw current at a time (I for the reason). For each half-line, 32 passes, p from 0 to 31:

1. at p = 0 and p = 16: the motor's next half-step, then wait 840 us;
2. shift in 384 bits, **dot 383 first, dot 0 last**: for each, set PD15 (1 if the dot belongs to this half and its byte is at most 8 p; 0 is black, 255 white), then PD13 high, then PD13 low. The data does not change
   around the clock pulse, so either edge may be the one the head takes; which it is is not known.
   **PD13 must stay high for more than one instruction at 144 MHz**: with the two writes of PD13 one
   behind the other the head shifts nothing in, and prints on every line what it held before; one
   `l.nop` between them was enough (M). Nothing else needs a wait;
3. latch: PB5 low, then high;
4. strobe: PA9 high for the time of this pass (below), then low.

So a dot's darkness is the number of passes it is heated in: 32 for 0, 1 for 248, none above. **Black and white** in one go: the same 32 passes with the test "its byte is at most 128" in all of them.

The motor makes **four half-steps a line**, two in each half-line. Phases in the order PD0, PE10, PA3, PE11, a cycle of eight that goes on from line to line and from a feed to a print:

    1010 0010 0110 0100 0101 0001 1001 1000

Printed line t is the first out for t = 0. A photo lies along the paper: its columns are lines, its top row is dot 0. 640 x 480 is printed as 512 lines of 384.

## Heat

The length of a strobe pulse, in units of 1.667 us (M), is chosen by the thermistor at the start of the job. In grey, add to the base one unit for every 8 dots that the pass heats; in black and white add nothing:

| ADC channel 1 | Base, grey | Base, black and white |
|---|---|---|
| above 749 | 96 | 60 |
| 700–749 | 84 | 54 |
| 650–699 | 84 | 48 |
| 600–649 | 72 | 42 |
| 550–599 | 48 | 36 |
| 500–549 | 36 | 30 |
| 450–499 | 0 | 24 |
| 405–449 | 0 | 24 |
| 404 or less | **refused** | refused |

(F for the numbers, which are those of the cameras as sold; M: photos and text printed with them look right.) For a darker print add 27 units in grey for each of three steps of density; in black and white the base is the table's plus 18, plus 30 for each step.
Those cameras also lengthen the pulse when the battery is low; by how much was not worked out. **Put a limit on the pulse in the one routine that raises PA9**: 120 units (200 us) covers the table at density 0, 201 units density 3 (M).

During a photo of 512 lines the thermistor went from 806 to 752 (M).

## Example

A whole job in black and white: 32 lines of a pattern of squares of 16 dots, then the feed. It takes as given [the start-up of the examples](../soc/programs.md#the-start-up-of-the-examples): r0 = 0, a stack, interrupts off, PA9 low, its macros,
and the CPU at 144 MHz, on which every wait here is counted.

**This drives the print head.** PA9 heats the dots for as long as it is high: it is raised in one routine only, `strobe`, which limits the time and lowers it again; PA9 is driven low before PB6 is raised;
no interrupt may come while PB6 is high; and every way out, the errors included, goes through `finish`, which switches off PA9, the motor and PB6 in that order.

```
    .equ    LINES, 32
    .macro  pin bank, mask, direction       # pins made the program's. bank: 0 A, 4 B, 0xc D, 0x10 E.
    setb    GPIOA_USE + \bank, \mask       # direction: clrb for outputs, setb for inputs. No pulls
    clrb    GPIOA_FEN + \bank, \mask
    clrb    GPIOA_140 + \bank, \mask
    \direction GPIOA_DIR + \bank, \mask
    clrb    GPIOA_FORCEH + \bank, \mask
    clrb    GPIOA_FORCEL + \bank, \mask
    clrb    GPIOA_PU + \bank, \mask
    clrb    GPIOA_PD + \bank, \mask
    .endm
    .macro  pause units                     # a wait in units of 1.667 us
    l.addi  r3, r0, \units
    l.jal   wait_units
    .endm

# "Pins", once at the program's start, the level before the direction: PA9 LOW FIRST, then PB6 low,
# PB5 high, the motor's phases PD0, PE10, PE11, PA3 low
    clrb    GPIOA, 0x200
    pin     0, 0x200, clrb
    clrb    GPIOB, 0x40
    pin     4, 0x40, clrb
    setb    GPIOB, 0x20
    pin     4, 0x20, clrb
    clrb    GPIOD, 1
    pin     0xc, 1, clrb
    clrb    GPIOE, 0xc00
    pin     0x10, 0xc00, clrb
    clrb    GPIOA, 8
    pin     0, 8, clrb
# "A job", 1: PA9 low; the I2C off
    clrb    GPIOA, 0x200
    field   PMUX_CON2, PMUX_CON2_I2C0, 0
    clrb    I2C0_CON, I2C0_CON_EN
# 2: PA7 not the UART's, a plain input; PA6 an input with pull-up
    field   PMUX_CON0, PMUX_CON0_UARTTX, 0
    pin     0, 0x80, setb
    pin     0, 0x40, setb
    setb    GPIOA_PU, 0x40
# 3: interrupts are off. PB6 HIGH: the head has its supply. From here on every way out is `finish`
    setb    GPIOB, 0x40
# 4
    pause   50                              # 83 us
    clrb    GPIOD, 0x8000                   # PD15, then PD13: plain outputs, low
    pin     0xc, 0x8000, clrb
    clrb    GPIOD, 0x2000
    pin     0xc, 0x2000, clrb
    pause   500                             # 833 us
# 5: paper? (PA7: 1 is none.) The thermistor, ADC channel 1 (soc/adc.md), to r5
    l.mfspr r3, r0, GPIOA
    l.andi  r3, r3, 0x80
    l.sfnei r3, 0
    l.bf    finish                          # NO PAPER: stop
    clrb    CLK_GAT0, CLK_GAT0_ADC
    wr      ADC_CON, ADC_CON_EN | 1
    wr      ADC_BAUD, 71
    pause   9                               # 14 us or more
    setb    ADC_CON, ADC_CON_START
    pause   1
1:  l.mfspr r5, r0, ADC_CON                 # while bit 6 is 1; give this wait an end, 5 ms
    l.andi  r5, r5, ADC_CON_BUSY
    l.sfnei r5, 0
    l.bf    1b
    l.mfspr r5, r0, ADC_DATA
    l.sfleui r5, 404
    l.bf    finish                          # TOO HOT (or, below 51, no thermistor): stop
    l.sfgtui r5, 999
    l.bf    finish                          # no thermistor: stop
    la      r4, heat                        # "Heat": the pulse's length for black and white, to r20
2:  l.lwz   r3, 0(r4)
    l.lwz   r20, 4(r4)
    l.addi  r4, r4, 8
    l.sfltu r5, r3
    l.bf    2b
# 6: the motor's phases all 0
    l.addi  r5, r0, 0
    l.jal   phases
    pause   504                             # 840 us
# 7: the lines. r14 the line, r16 the half-line (0 the even dots, 1 the odd), r18 the pass
    l.addi  r10, r0, 0                      # the place in the motor's cycle of eight
    l.addi  r14, r0, 0
line:
    l.addi  r16, r0, 0
half:
    l.addi  r18, r0, 0
pass:
    l.andi  r3, r18, 15                     # "A line", 1: at passes 0 and 16 a half-step, then 840 us
    l.sfnei r3, 0
    l.bf    3f
    l.jal   step
    pause   504
3:  l.mfspr r11, r0, GPIOD                  # 2: 384 bits, dot 383 first. r11: bank D with PD13, PD15 low
    li      r4, ~0xa000
    l.and   r11, r11, r4
    l.addi  r22, r0, 383
dot:
    l.xor   r3, r22, r16
    l.andi  r3, r3, 1                       # 0: the dot is of this half-line
    l.srli  r4, r22, 4
    l.srli  r5, r14, 4
    l.xor   r4, r4, r5
    l.andi  r4, r4, 1                       # 1: the pattern is black here. A picture: its byte is at most 128
    l.or    r5, r11, r0
    l.sfnei r3, 0
    l.bf    4f
    l.sfeqi r4, 0
    l.bf    4f
    l.ori   r5, r11, 0x8000                 # PD15 high: the dot will be heated
4:  l.mtspr r0, r5, GPIOD                   # the data,
    l.ori   r3, r5, 0x2000
    l.mtspr r0, r3, GPIOD                   # then PD13 high, not for one instruction only,
    l.nop
    l.nop
    l.nop
    l.nop
    l.mtspr r0, r5, GPIOD                   # then PD13 low
    l.addi  r22, r22, -1
    l.sfgesi r22, 0
    l.bf    dot
    clrb    GPIOB, 0x20                     # 3: the latch: PB5 low, then high
    setb    GPIOB, 0x20
    l.or    r3, r20, r0                     # 4: the strobe
    l.jal   strobe
    l.addi  r18, r18, 1
    l.sfnei r18, 32
    l.bf    pass
    wr      WDT_CON, WDT_CON_FEED | 5       # after each half-line: the watchdog, and the paper
    l.mfspr r3, r0, GPIOA
    l.andi  r3, r3, 0x80
    l.sfnei r3, 0
    l.bf    finish                          # NO PAPER: stop
    l.addi  r16, r16, 1
    l.sfnei r16, 2
    l.bf    half
    l.addi  r14, r14, 1
    l.sfnei r14, LINES
    l.bf    line
# "A job", 8: the feed, 80 lines: four half-steps 2.1 ms apart, then 5 ms
    l.addi  r14, r0, 80
feed:
    l.addi  r16, r0, 4
5:  l.jal   step
    pause   1260
    l.addi  r16, r16, -1
    l.sfnei r16, 0
    l.bf    5b
    pause   3000
    wr      WDT_CON, WDT_CON_FEED | 5
    l.addi  r14, r14, -1
    l.sfnei r14, 0
    l.bf    feed
# 9, ALWAYS: PA9 low, the motor's phases 0, PB6 low, in this order
finish:
    clrb    GPIOA, 0x200
    l.addi  r5, r0, 0
    l.jal   phases
    clrb    GPIOB, 0x40
#   here: PD13, PD15, PA6, PA7 and the I2C back as they were. The watchdog runs: go on feeding it, or stop it
    l.j     printed

# THE ONE ROUTINE THAT RAISES PA9. r3: the pulse in units of 1.667 us, 120 (200 us) at most
strobe:
    l.sfleui r3, 120
    l.bf    1f
    l.addi  r3, r0, 120                     # the limit
1:  l.muli  r3, r3, 40                      # a unit is 40 turns of 6 cycles at 144 MHz
    l.mfspr r4, r0, GPIOA
    l.addi  r5, r0, -513                    # the mask fffffdff
    l.and   r4, r4, r5
    l.ori   r5, r4, 0x200
    l.mtspr r0, r5, GPIOA                   # PA9 high: heating
2:  l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    2b
    l.mtspr r0, r4, GPIOA                   # PA9 LOW
    l.jr    r9
# The motor's next half-step. r10: the place in the cycle
step:
    la      r4, cycle
    l.slli  r3, r10, 2
    l.add   r4, r4, r3
    l.lwz   r5, 0(r4)
    l.addi  r10, r10, 1
    l.andi  r10, r10, 7
# The phases in r5: PD0 in bit 0, PA3 in bit 3, PE10 and PE11 in bits 10 and 11
phases:
    l.mfspr r3, r0, GPIOD
    l.addi  r4, r0, -2
    l.and   r3, r3, r4
    l.andi  r4, r5, 1
    l.or    r3, r3, r4
    l.mtspr r0, r3, GPIOD                   # PD0
    l.mfspr r3, r0, GPIOA
    l.addi  r4, r0, -521                    # the mask fffffdf7: PA3, and PA9 written low
    l.and   r3, r3, r4
    l.andi  r4, r5, 8
    l.or    r3, r3, r4
    l.mtspr r0, r3, GPIOA                   # PA3
    l.mfspr r3, r0, GPIOE
    l.addi  r4, r0, -3073                   # the mask fffff3ff
    l.and   r3, r3, r4
    l.andi  r4, r5, 0xc00
    l.or    r3, r3, r4
    l.mtspr r0, r3, GPIOE                   # PE10, PE11
    l.jr    r9
wait_units:                                 # r3 units of 1.667 us: 40 turns of 6 cycles each at 144 MHz
    l.muli  r3, r3, 40
1:  l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    1b
    l.jr    r9
cycle:                                      # 1010 0010 0110 0100 0101 0001 1001 1000 of PD0, PE10, PA3, PE11
    .word   0x009, 0x008, 0x408, 0x400, 0xc00, 0x800, 0x801, 0x001
heat:                                       # from this reading of the thermistor up: this many units
    .word   750, 60,  700, 54,  650, 48,  600, 42,  550, 36,  500, 30,  405, 24
printed:
```

Run in an emulator of this camera, whose head, motor and paper are its author's model: with paper and a thermistor reading of 812 the strip it draws showed the two rows of squares, 32 lines, and the feed after them; every one of the 2048 pulses on PA9 lasted 100 us (60 units);
the supply was on for 1.53 s, a line taking 14.3 ms; with no paper, and with a reading of 400, PB6 went low again after 1 ms with no pulse on PA9 and no step of the motor; with the paper running out after 0.2 s the job ended at the next half-line; and the emulator, which refuses PA9 high for more than 1 ms, PA9 or a phase raised without PB6 and PB6 raised with PA9 high, refused nothing.
**Run on the camera**: the two rows of squares came out solid and in their places, and the job took
1.53 s. Before trying it on one: [what must not be done](board.md#what-must-not-be-done).

## Times

| | | Known |
|---|---|---|
| a printed line | 20.0 ms | M |
| a fed line | 13.34 ms | M |
| a photo, 512 lines and the feed | supply on for 12.8 s | M |
| pause between two jobs | none needed as far as known: the cameras as sold take none | F |

## Traps

- **A camera's original firmware leaves PA9 high**: a program loaded over USB after it must drive it low before anything else (M).
- Paper jams, an open cover and a stuck motor are not seen by anything.
- Nothing else runs meanwhile: no USB, no sound; the watchdog must be fed. **A feed starts a stopped watchdog** ([soc/clocks-power.md](../soc/clocks-power.md#watchdog)): a program that had stopped it must stop it again after the job (`0x5500` to `WDT_CON` (`0x880c`)), or go on feeding it, else the camera restarts some seconds later. Let the screen finish its picture and the UART its text first.
- Paper width, dots to the millimetre and the head's type are not known.

**Sources.** [The print of a photo, measured](../../../re/printer/photo-print.md); the steps before it: [1](../../../re/printer/printer1.md), [2](../../../re/printer/printer2.md), [3](../../../re/printer/printer3.md), [4](../../../re/printer/printer4.md).
