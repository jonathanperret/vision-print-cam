# Pins

Five banks, A to E, of 16 pins; which of the 80 leave the chip's package is not known. What each does on this camera: [../camera/board.md](../camera/board.md). The pins as used below work on the camera (M).

## Registers of a bank

At the address + 0, 4, 8, `c`, `0x10` for A to E. Bit n is pin n.

| Address | Name here | 1 means | Known |
|---|---|---|---|
| `0x8000` | level | read: the pin is high. Written: drive high | M |
| `0x8040` | direction | input | M |
| `0x8080` | pull-up | on | F |
| `0x80c0` | pull-down | on | F |
| `0x8100` | peripheral | set for pins of a peripheral, cleared for the program's | F, role ? |
| `0x8140` | | cleared for the program's pins | F, ? |
| `0x8180` | | never seen written by code that runs | ? |
| `0x81c0`, `0x8200` | force high, force low | the pin is held so whatever the level register says; seen with an LED on another camera | O |
| `0x8380` | in use | set for the program's pins, and for the screen's and the I2C's; what it changes is not known (below) | F, role ? |

The strength of the pulls and of the outputs is unknown.

**A pin of the program's**, in this order (F M): set the bit in `0x8380`; clear it in `0x8100` and `0x8140`; write the direction; clear the two forces; set or clear the two pulls. For an output write the level first, so that it never shows the other one.

**A pin of a peripheral**: set the bit in `0x8100`, write its direction in `0x8040` (the peripheral does not do it), and give the function its choice in the pin mux below. Setting the bit in `0x8380` too does no harm
and is what this page advises, but only some set-ups do it.

**Where `0x8380` is set, and where not** (F, the cameras as sold): set for every pin made the program's by their usual routine, for the screen's pins and for the I2C's (PD13, PD15). **Not** set for the UART's
output (PA7), the flash's pins, the card's, or the sensor's data and clock: those work without (M for the flash, the card and the sensor, with the bits as the cameras leave them). A second routine of theirs makes a pin the program's
with the bit cleared. So the bit is not what lets a pin work, as far as these cases show; what it does is not known.

A read, change and write of a level register touches its 15 neighbours too: reading gives the state of the pins, not what was written. For an output with a heavy load the two may differ (I).

## What is routed where

This is pin multiplexing (alternate functions). Each function that can be on several pins has a **pin mux** field, which takes the number of a choice. 0 is "nowhere" where known.

| Pin mux | Field | Function | Choices seen |
|---|---|---|---|
| 0 | `0x8340` 19:15 | ? | |
| 1 | `0x8340` 14:10 | ? | |
| 2 | `0x8340` 9:5 | UART output | 6: PA7 |
| 3 | `0x8340` 4:0 | UART input | 0: none. Others not known |
| 4 | `0x8344` 24:22 | ? | |
| 5 | `0x8344` 21:20 | flash | 1: PA8, PA10, PA11; 2: chip select PA9 |
| 6 | `0x8344` 19:17 | ? | |
| 7 | `0x8344` 16 | SD card | 1: PA0, PA1, PA2 (and PA3, PE10, PE11 with four lines) |
| 8, 9, 10, 11 | `0x8344` 15:12, 11:8, 7:4, 3:0 | PWM outputs of timers 3, 2, 1, 0 | [timers.md](timers.md#pwm-output) has the pins |
| 12 | `0x8348` 20 | ? | |
| 13 | `0x8348` 19:17 | ? | |
| 14 | `0x8348` 16:14 | parallel output | 1: PC5–10, PE1–4; 7: PD4–13 |
| 15 | `0x8348` 11:10 | sensor clock | 2: PD10 |
| 16 | `0x8348` 9:6 | screen | 13: PC5–12, PE1–4 |
| 17 | `0x8348` 5:3 | second I2C | 7: PD0, PD1 |
| 18 | `0x8348` 2:0 | I2C | 3: PD13, PD15 |

(F; M for 2, 5, 7, 15, 16, 18.)

The sensor's data pins (PD2–9, 11, 12, 14) have no pin mux field that we know of.

## Pin interrupts

Read in code (F); not tried. Line 7, 16 sources. **Which pin is source n is not known.**

| Register | Meaning |
|---|---|
| `0x83c0` | bit n: source n on |
| `0x83c4`, `0x83c8` | kind of event, one bit each in both: mode 0 = 0, 1; mode 1 = 1, 1; mode 2 = 0, 0; mode 3 = 1, 0. Edges and levels, which is which ? |
| `0x83cc` | read 15:0: pending; write 1 << (n + 16): acknowledge |

## Example

An output and an input, in assembler. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros. Bank B's registers are those of the table + 4.

```
# The lamp (torch) on: PB0 the program's, an output, high
    setb    0x8004, 1               # the level first: high
    setb    0x8384, 1               # in use
    clrb    0x8104, 1               # the program's
    clrb    0x8144, 1
    clrb    0x8044, 1               # direction: output
    clrb    0x81c4, 1               # no force
    clrb    0x8204, 1
    clrb    0x8084, 1               # no pulls
    clrb    0x80c4, 1

# PB2, a pin with no use known on this camera: an input with its pull-up. Its level to r5
    setb    0x8384, 4
    clrb    0x8104, 4
    clrb    0x8144, 4
    setb    0x8044, 4               # direction: input
    clrb    0x81c4, 4
    clrb    0x8204, 4
    setb    0x8084, 4               # pull-up on
    clrb    0x80c4, 4               # pull-down off
    l.mfspr r5, r0, 0x8004          # the pins of bank B as they are
    l.srli  r5, r5, 2
    l.andi  r5, r5, 1               # 1: PB2 is high
```

Run in an emulator of this camera only: PB0 read high afterwards, r5 was 1, and its log had no complaint. The emulator takes PB2 for a pin with nothing on it, which follows its pull; whether anything is on it on the camera is not known. **Not run on a camera.**

## Traps

- On this board **a wrong pin can heat the print head or drive the motor**: read [what must not be done](../camera/board.md#what-must-not-be-done) first.
- Pins keep what the program before left.

**Sources.** [The pins on the other cameras](../../../re/soc/gpio.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
