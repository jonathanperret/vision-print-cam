# Printer

A thermal print head of **384 dots** and a stepper motor, both driven by the program pin by pin: no block of the chip helps. Ours: [printhead.rs](../../../rust-sdk/apx/src/printhead.rs), which prints as the stock firmware does (M). Story and measurements: [photo-print.md](../../../re/printer/photo-print.md), [printer1.md](../../../re/printer/printer1.md) to
[printer4.md](../../../re/printer/printer4.md).

**Read [what must not be done](board.md#what-must-not-be-done) first.** An error here can burn dots.

## Pins

| Pin | What |
|---|---|
| PB6 | supply of the head (and of the paper sensor): 1 on |
| PA9 | strobe: **1 heats** the dots that are latched |
| PB5 | latch: a low pulse takes over what was shifted in |
| PD13, PD15 | clock, data (1 heats) of the shift register, dot 383 first |
| PD0, PE10, PA3, PE11 | motor phases |
| PA7 | paper: 0 there, 1 none. Valid only with PB6 on |
| PA6 | thermistor, ADC channel 1: **lower is hotter** |

## A job

1. PA9 low, output. I2C off (field 2:0 of `0x8348` = 0, bit 7 of `0x9094` = 0). PD13, PD15 outputs, low.
2. Interrupts off. PB6 high. Wait as the stock does. Paper there? Thermistor above 404?
3. For each line, the two half-lines and the 32 passes below, feeding the watchdog.
4. Feed: 80 lines after a page in the stock firmware, so that the paper can be torn.
5. PA9 low, motor off, PB6 low, in this order. Pins and I2C back.

## A line

Grey is made by passes. The dots are heated in two half-lines, the even ones, then the odd ones, so that half as many draw current at a time (I for the reason). For each half-line, 32 passes, p from 0 to 31:

1. shift in 384 bits: dot k is 1 if it belongs to this half and its byte is at most 8 p. 0 is black, 255 white;
2. latch;
3. strobe for the time of this pass.

So a dot's darkness is the number of passes it is heated in: 32 for 0, 1 for 248, none above.

The motor makes a half-step at passes 0 and 16 of each half-line: **four half-steps a line**. Phases in the order PD0, PE10, PA3, PE11:

    1010 0010 0110 0100 0101 0001 1001 1000

Printed line t is the first out for t = 0. A photo lies along the paper: its columns are lines, its top row is dot 0. 640 x 480 is printed as 512 lines of 384.

## Heat

The pulse, in units of 1.667 us (M: the stock busy loops last 1.333 times what their name says), is chosen by the thermistor at the start of the job, plus something for the number of dots on:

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

(F `0x02049a74`, `0x0204abe8`, `0x0204b054`.) Densities 1 to 3 add 27 each in grey, 30 each in black and white, over 18. The stock firmware adds for a low battery; ours takes it as full. Limit of ours: 120 units, 200 us; 201 with density 3.

During a photo of 512 lines the thermistor went from 806 to 752 (M).

## Times

| | | Known |
|---|---|---|
| a printed line | 20.0 ms | M |
| a fed line | 13.34 ms | M |
| a photo, 512 lines and the feed | supply on for 12.8 s | M |
| pause between two jobs | none in the stock firmware | F |

## Traps

- The stock firmware leaves PA9 **high** after its set-up (`0x0204ab54`).
- Paper jams, an open cover and a stuck motor are not seen by anything.
- Nothing else runs meanwhile: no USB, no sound; the watchdog must be fed.
- After a start from the flash the pins have to be set up as `0x0204a9dc` does: `printhead::cold_setup`.
- Paper width, dots to the millimetre and the head's type are not in our notes.
