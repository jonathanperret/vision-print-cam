# Image sensors

Two of the same kind, on one bus, **one at a time**: index 0 is the front lens, index 1 the selfie lens on the screen's side, whose picture is mirrored (M). ID `0x39` at register 1 of page 0, I2C address `0x42` to write and `0x43` to read. The type is not known by name: `0x39` is only what the register says. The start below gives pictures on the camera (M). The picture's way into RAM: [soc/capture.md](../soc/capture.md).

## Pins and clock

I2C on PD13 and PD15 (**shared with the print head**), clock PD10, data and sync PD2–9, 11, 12, 14; power-down, active high: PD1 for index 0, `PWR_CON0` (`0x8868`) bit 12 for index 1. Supply: supply output 0 of `PWR_CON0` ([clocks-power.md](../soc/clocks-power.md#analog-supplies-of-the-chip)).

- **Data and sync**: PD2–9, 11, 12, 14 (mask `5bfc` of bank D) inputs in `GPIOD_DIR` (`0x804c`); set `5ffc` in `GPIOD_FEN` (`0x810c`) (that takes PD10 in).
- **Clock** of f Hz on PD10: PD10 an output; clear, then set, bit 26 of `CLK_CON2` (`0x8850`); bits 11:10 of `PMUX_CON2` (`0x8348`) = 2; clear bit 5 of `CLK_CON0` (`0x8848`); bits 12:8 of `CLK_CON1` (`0x884c`) = 288,000,000 / f − 1 (17 for 16 MHz, 11 for 24 MHz).
- **I2C**: [soc/i2c.md](../soc/i2c.md).

(M.)

## Start

1. After power-up, supplies and supply output 0 on for **525 ms** before the first word to a sensor (M, Julien Dorra, on a camera of this model).
2. Choose:
   - index 0: `PWR_CON0` (`0x8868`) bit 12 on; 50 ms; PD1 output, low; 50 ms; high; 20 ms; low.
   - index 1: PD1 output, high; 50 ms; bit 12 off; 50 ms; on; 20 ms; off.
3. 50 ms; clock at 16 MHz on PD10 (`CLK_CON1` (`0x884c`) 12:8 = 288 MHz / f − 1); I2C at 200 kHz; a stop on the bus; 20 ms.
4. Read register 1 of page 0 (`fd` = 0): `0x39`.
5. 1 ms; supply output 0 at level `0e` (bits 4:0 of `PWR_CON0`, bit 5 kept on; the level was `0x10` since the [power-up](power.md#turning-on), and this step lowers it for this sensor: both values are the code's, F M); 1 ms; clock at 24 MHz.
6. Write [the table](#the-register-table): 349 pairs of register and value, with a wait of 10 ms after the first.
7. Page 0 register `0x31` = `0x07` for index 0, `0x03` for index 1: orientation.
8. Then the capture. The stock firmware waits 400 ms first (`0x02049634`, F); it is not needed (M, both lenses, waits of 0 to 400 ms).

The waits of steps 2 and 3, and the 20 ms the stock firmware leaves before it reads the ID (F), can be much shorter: with all of them at a twenty-fifth (2 and 0.8 ms) both lenses started every time, with none at all neither did (M). Our library
uses a fifth.

A lens forgets its registers when the other one is chosen: without step 6 it answers, but no picture comes (M).

**The first pictures are dark in a dim room.** The automatic exposure starts with the lowest gain (page 0, `0x23` = `10`) and raises it a step every two pictures: `10`, `30`, `90`, `f0` (M). Written after the start, the
register goes back to `10`, with the automatic exposure on or off (M). At 12 pictures a second the highest gain comes 0.7 s after step 7; with the longest exposure held at 30 ms (page 1, `0x02` = 3), so 30 pictures a second, 0.2 s after it (M).
Raising the longest exposure to `8` then makes one picture black, about 80 ms later (M).

### Example

Steps 2 to 7 for index 0, the front lens. It takes as given [the start-up of the examples](../soc/programs.md#the-start-up-of-the-examples) (r0 = 0, a stack, its macros, the CPU at 144 MHz), the supplies on for 525 ms, and the routines `send`, `i2c_send`, `i2c_done` and `i2c_stop`
of [the example of soc/i2c.md](../soc/i2c.md#example), whose set-up of the bus stands where step 3 names it.

```
    setb    PWR_CON0, PWR_CON0_OUT1EN # 2, index 0: the selfie sensor's power-down on
    wait    50
    clrb    GPIOD, 2                #    PD1 the program's, an output, low
    setb    GPIOD_USE, 2
    clrb    GPIOD_FEN, 2
    clrb    GPIOD_140, 2
    clrb    GPIOD_DIR, 2
    wait    50
    setb    GPIOD, 2                #    high
    wait    20
    clrb    GPIOD, 2                #    low: the front sensor is awake
    wait    50                      # 3
    setb    GPIOD_DIR, 0x5bfc       #    data and sync: inputs, the peripheral's (with PD10)
    setb    GPIOD_FEN, 0x5ffc
    clrb    GPIOD_DIR, 0x400        #    the clock on PD10: an output
    clrb    CLK_CON2, CLK_CON2_SENRST #    bit 26 cleared, then set
    setb    CLK_CON2, CLK_CON2_SENRST
    field   PMUX_CON2, PMUX_CON2_SENCLK, PMUX_CON2_SENCLK_PD10 #    pin mux 15 = 2
    clrb    CLK_CON0, CLK_CON0_SENCLK
    field   CLK_CON1, CLK_CON1_SENDIV, 17 << CLK_CON1_SENDIV_POS #    288,000,000 / 16,000,000 - 1
#   here: the set-up of the I2C (soc/i2c.md)
    l.jal   i2c_stop                #    a stop on the bus
    wait    20
#   4: here: read register 1 as in soc/i2c.md; it is 0x39
    wait    1                       # 5
    field   PWR_CON0, PWR_CON0_OUT0LVL, 0x0e #    supply output 0 at level 0e, bit 5 kept
    wait    1
    field   CLK_CON1, CLK_CON1_SENDIV, 11 << CLK_CON1_SENDIV_POS #    the clock at 24 MHz
    la      r7, table               # 6: the table, a word for each pair: register << 8, value
    l.addi  r8, r0, 349
pair:
    wr      I2C0_CMD, I2C0_CMD_START #    start
    send    0x42
    l.lwz   r3, 0(r7)
    l.srli  r3, r3, 8               #    the register
    l.jal   i2c_send
    l.lbz   r3, 0(r7)               #    the value: the word's low byte, which is its first
    l.jal   i2c_send
    l.jal   i2c_stop
    l.sfnei r8, 349                 #    10 ms after the first pair
    l.bf    1f
    wait    10
1:  l.addi  r7, r7, 4
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    pair
    wr      I2C0_CMD, I2C0_CMD_START # 7: orientation, register 31 of page 0 = 07 for index 0
    send    0x42
    send    0x31
    send    0x07
    l.jal   i2c_stop
    l.j     sensor_set
table:
    .word   0xfd00, 0x1d25, 0x3107, 0x3201      # and so on: the 349 pairs of the table below
sensor_set:
```

Run in an emulator of this camera, with the whole table in place of the four words and a model of
the two sensors that sends pictures once the table's timing registers are written: the ID read was
`0x39`, the model took the 349 pairs and
sent pictures, and the log had no complaint. The emulator's stop before any start ends like every
other; whether it does on the camera's controller is read from the steps above, not seen.
**Run on the camera**, with the whole table: the ID read was `0x39`, the writing of the 349
pairs came to its end, and the sensor sent pictures ([../soc/capture.md](../soc/capture.md#example)).
The stop on the bus was not the first thing there: the example of the I2C had run just before.

The result: 640 x 480, YUV, about 12 pictures a second in normal light (M). Sensors with other IDs (`3a`, `0x35`, `0x20`, all of 640 x 480) are provided for in the cameras' original firmware (F): another batch of this
camera may have one, and would need another table, which is not given here.

## The register table

For ID `0x39`. Pairs of register and value in hexadecimal, to be written in this order, row by row (F: the table the cameras as sold write; M: pictures are right with it). `fd` chooses the page.

```
fd 00  1d 25  31 07  32 01  30 01  f0 ff  f1 ff  f2 ff  f3 ff  fc 50  fd 01  5d 01
34 eb  35 10  fd 00  03 03  04 6c  24 10  ef 40  06 00  09 00  0a 80  10 07  11 04
16 01  19 22  1e 58  29 48  13 37  14 01  25 01  2a 06  27 01  54 00  55 10  58 38
5d 12  63 00  64 00  66 28  68 2a  72 3a  73 0a  75 48  76 0a  1f 77  20 07  fb 16
fd 01  f2 69  f7 97  02 08  03 01  06 8a  08 01  fd 02  b8 40  b9 ff  ba 30  bb 35
bc f0  bd 60  be b8  bf 04  d0 b8  d1 04  fd 01  c0 1f  c1 18  c2 15  c3 13  c4 13
c5 12  c6 12  c7 11  c8 11  c9 11  ca 10  f3 10  f4 10  fd 01  04 f0  05 10  0a 30
0b 10  fd 01  cb 30  cc 30  cd 03  ce 05  fd 00  fb 16  35 aa  fd 01  1e 00  20 00
84 0f  85 16  86 10  87 1f  88 08  89 0a  8a 07  8b 18  8c 02  8d 05  8e 05  8f 12
90 1d  91 15  92 20  93 1d  94 18  95 15  96 1d  97 18  98 18  99 15  9a 20  9b 1a
e8 20  e9 08  ea 80  bd 1e  be 00  fd 01  a4 00  0e 80  18 40  0f 30  10 98  11 78
12 88  13 88  14 7f  15 88  16 f8  17 98  6e 00  6f 07  70 10  71 17  72 21  73 35
74 46  75 5a  76 69  77 85  78 96  79 a7  7a b3  7b c0  7c ca  7d d3  7e db  7f e2
80 e8  81 ed  82 f2  83 f8  fd 02  09 06  0d 1a  1c 09  1d 03  1e 10  1f 06  fd 01
32 00  fd 02  26 e2  27 bb  10 00  11 00  18 17  19 36  2a 01  2b 10  28 f8  29 08
66 5f  67 7f  68 e0  69 10  6a a6  7c 3a  7d 75  7e 10  7f 2a  80 aa  70 10  71 60
72 3a  73 56  74 aa  6b ff  6c 50  6d 50  6e 70  6f 6a  61 ff  62 30  63 70  64 85
65 6a  75 80  76 09  77 02  0e 12  3b 09  48 ea  49 fc  4a 05  02 00  03 88  f5 fe
22 fe  20 fe  f7 fe  fd 02  de 0f  cf 00  d7 1a  d8 2a  d9 30  da 40  dc 07  e8 80
e9 80  ea 80  eb f0  ec 60  ed 50  ee 40  ef 30  d3 30  d4 c0  d5 50  d6 0b  f0 7f
fd 01  b1 20  fd 02  dc 05  05 08  fd 01  26 33  27 99  62 f0  63 80  64 80  65 20
fd 02  dd ff  fd 01  a8 00  a9 09  aa 09  ab 0c  d3 00  d4 09  d5 09  d6 0c  cf ff
d0 f0  d1 80  d2 80  df ff  e0 f0  e1 d0  e2 80  e3 ff  e4 f0  e5 d0  e6 80  fd 02
15 e0  16 a0  a0 92  a1 e6  a2 08  a3 f9  a4 84  a5 03  a6 fd  a7 fc  a8 87  ac 82
ad da  ae 24  af e3  b0 91  b1 0c  b2 cd  b3 1f  b4 94  fd 01  b3 a0  b4 a0  b5 90
b6 80  b7 a0  b8 a0  b9 90  ba 80  fd 01  bf ff  00 00  fd 01  a4 00  a5 1f  a6 50
a7 65  fd 02  30 38  31 40  32 40  33 ff  35 60  36 28  37 07  38 08  e6 8f  fd 01
1b 15  1c 1a  1d 0c  fd 01  32 15  33 ef  36 10  f6 90  f5 10  d7 3a  d8 35  d9 30
da 40  db 40  dc 3a  dd 30  de 00  e7 3a  9c 77  9d 55  9e 11  9f 11  fd 00  1c 00
fd 00
```

## Registers of the sensor

In pages chosen by register `fd`. The table leaves page 0 chosen (its last pair is `fd 00`); write `fd` before a register of another page. The ID, the table, the orientation, the exposure, the gain, the brightness and the automatic white balance have been tried on this camera (M).

| Page, register | Meaning |
|---|---|
| 0, `0x01` | ID |
| 0, `0x03`, `0x04` | exposure in lines of 66.6 us, high byte first; keeps what is written only with the automatic off |
| 0, `0x05`, `0x06` | extra lines in each picture: slows the rate. Only the low byte, `0x06`, can be written: `0x05` reads 0 after 1 or 2 is written, and the rate stays (M) |
| 0, `0x08`–`0x29` | timing; the table sets 17 of them, before the pictures start. While pictures come, `0x13`, `0x20` and `0x29` changed by one bit, and put back, did not stop them; `0x08` keeps `00` (M). The others were not tried |
| 0, `0x31` | bits 0 and 1 mirror; this camera's values above |
| 1, `0x02` | longest exposure of the automatic, in steps of 10 ms, 8 by the table. 3 or less gives 30 pictures a second, 4 25, 5 20, 8 12.4 |
| 1, `0x04` | gain, `f0` by the table; lower is darker (M) |
| 1, `0x12` | contrast on another camera with this sensor (O). Here it keeps what is written, `0x00` to `a0`, and changed nothing in the picture, with the automatic exposure or without (M) |
| 1, `0x18` | brightness, `0x40` by the table; **higher is darker** |
| 1, `0x32` | bit 0 automatic exposure, bit 4 automatic white balance |
| 1, `0x47`, `0x48`, `0x49` | colour effect: 0 for none |

## Traps

- Nothing on the I2C while the printer's supply is on; after a print set the I2C's pins up again.
- The other camera's sensor reset is PD0: here a motor phase.
- Changing the lens takes about a quarter of a second plus the table.

**Sources.** [The sensors in the original firmware](../../../re/sensor/notes.md); [the sensor's controls on another camera](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/camera-controls.md), by [matu6968](https://github.com/matu6968/appotech-sdk).
