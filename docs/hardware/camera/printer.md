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

1. PA9 low, an output. The I2C off: bits 2:0 of `0x8348` = 0, bit 7 of `0x9094` = 0.
2. PA7 a plain input without pulls (if the UART had it: bits 9:5 of `0x8340` = 0, its bit in `0x8100` cleared). PA6 an input with pull-up.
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
   around the clock pulse, so either edge may be the one the head takes; which it is is not known. No wait is needed between the writes (M, at 144 MHz);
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
- Nothing else runs meanwhile: no USB, no sound; the watchdog must be fed. **A feed starts a stopped watchdog** ([soc/clocks-power.md](../soc/clocks-power.md#watchdog)): a program that had stopped it must stop it again after the job (`0x5500` to `0x880c`), or go on feeding it, else the camera restarts some seconds later. Let the screen finish its picture and the UART its text first.
- Paper width, dots to the millimetre and the head's type are not known.

**Sources.** [The print of a photo, measured](../../../re/printer/photo-print.md); the steps before it: [1](../../../re/printer/printer1.md), [2](../../../re/printer/printer2.md), [3](../../../re/printer/printer3.md), [4](../../../re/printer/printer4.md).
