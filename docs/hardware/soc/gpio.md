# Pins

Five banks, A to E, of up to 16 pins; which of them leave the chip's package is not known. What each
does on this camera: [../camera/board.md](../camera/board.md). The pins as used below work on the
camera (M).

## Registers of a bank

At the address + 0, 4, 8, `c`, `0x10` for A to E. Bit n is pin n. The table has bank A's names; the others have the same endings after `GPIOB`, `GPIOC`, `GPIOD` and `GPIOE` (`GPIOD_DIR` is `0x804c`).

| Address | Name here | 1 means | Known |
|---|---|---|---|
| `GPIOA` (`0x8000`) | level | read: the pin is high. Written: drive high | M |
| `GPIOA_DIR` (`0x8040`) | direction | input | M |
| `GPIOA_PU` (`0x8080`) | pull-up | on | F M |
| `GPIOA_PD` (`0x80c0`) | pull-down | on | F M |
| `GPIOA_FEN` (`0x8100`) | peripheral | set for pins of a peripheral, cleared for the program's | F, role ? |
| `GPIOA_140` (`0x8140`) | | cleared for the program's pins | F, ? |
| `GPIOA_180` (`0x8180`) | | never seen written by code that runs | ? |
| `GPIOA_FORCEH` (`0x81c0`), `GPIOA_FORCEL` (`0x8200`) | force high, force low, as other firmware uses them | **they change nothing that was seen** (M): an output (PA7) keeps the level written, and an input (PA4, PB3) reads as with no pull, or as its pull if one is on. Cleared for the program's pins | F M |
| `GPIOA_USE` (`0x8380`) | in use | set for the program's pins, and for the screen's and the I2C's; what it changes is not known (below) | F, role ? |

The strength of the pulls and of the outputs is unknown. With no pull an input that floats keeps its
last level for a while (PA4) or falls to 0 (PB3), 20 ms after (M).

**Pins that are not there** (M): PA13 to PA15 and PB7 to PB15 read 0, and the bits of their
direction, pull-up and in-use registers do not keep a 1. Banks C to E were not looked at. PA5, PA12,
PB2 and PB4 are there, but read 0 even with the pull-up on: something holds them low, or they have
no input (M, cause ?).

**A pin of the program's**, in this order (F M): set the bit in `GPIOA_USE` (`0x8380`); clear it in `GPIOA_FEN` (`0x8100`) and `GPIOA_140` (`0x8140`); write the direction; clear the two forces; set or clear the two pulls. For an output write the level first, so that it never shows the other one.

**A pin of a peripheral**: set the bit in `GPIOA_FEN` (`0x8100`), write its direction in `GPIOA_DIR` (`0x8040`) (the peripheral does not do it), and give the function its choice in the pin mux below. Setting the bit in `GPIOA_USE` (`0x8380`) too does no harm
and is what this page advises, but only some set-ups do it.

**Where `GPIOA_USE` (`0x8380`) is set, and where not** (F, the cameras as sold): set for every pin made the program's by their usual routine, for the screen's pins and for the I2C's (PD13, PD15). **Not** set for the UART's
output (PA7), the flash's pins, the card's, or the sensor's data and clock: those work without (M for the flash, the card and the sensor, with the bits as the cameras leave them). A second routine of theirs makes a pin the program's
with the bit cleared. So the bit is not what lets a pin work, as far as these cases show; what it does is not known.

A read, change and write of a level register touches its 15 neighbours too: reading gives the state of the pins, not what was written. For an output with a heavy load the two may differ (I).

## What is routed where

This is pin multiplexing (alternate functions). Each function that can be on several pins has a **pin mux** field, which takes the number of a choice. 0 is "nowhere" where known.

| Pin mux | Field | Function | Choices seen |
|---|---|---|---|
| 0 | `PMUX_CON0` (`0x8340`) 19:15 | ? | |
| 1 | `PMUX_CON0` 14:10 | ? | |
| 2 | `PMUX_CON0` 9:5 | UART output | 6: PA7 |
| 3 | `PMUX_CON0` 4:0 | UART input | 0: none. Others not known |
| 4 | `PMUX_CON1` (`0x8344`) 24:22 | ? | |
| 5 | `PMUX_CON1` 21:20 | flash | 1: PA8, PA10, PA11; 2: chip select PA9 |
| 6 | `PMUX_CON1` 19:17 | ? | |
| 7 | `PMUX_CON1` 16 | SD card | 1: PA0, PA1, PA2 (and PA3, PE10, PE11 with four lines) |
| 8, 9, 10, 11 | `PMUX_CON1` 15:12, 11:8, 7:4, 3:0 | PWM outputs of timers 3, 2, 1, 0 | [timers.md](timers.md#pwm-output) has the pins |
| 12 | `PMUX_CON2` (`0x8348`) 20 | ? | |
| 13 | `PMUX_CON2` 19:17 | ? | |
| 14 | `PMUX_CON2` 16:14 | parallel output | 1: PC5–10, PE1–4; 7: PD4–13 |
| 15 | `PMUX_CON2` 11:10 | sensor clock | 2: PD10 |
| 16 | `PMUX_CON2` 9:6 | screen | 13: PC5–12, PE1–4 |
| 17 | `PMUX_CON2` 5:3 | second I2C | 7: PD0, PD1 |
| 18 | `PMUX_CON2` 2:0 | I2C | 3: PD13, PD15 |

(F; M for 2, 5, 7, 15, 16, 18.)

The sensor's data pins (PD2–9, 11, 12, 14) have no pin mux field that we know of.

## Pin interrupts

Read in code (F); not tried. Line 7, 16 sources. **Which pin is source n is not known.**

| Register | Meaning |
|---|---|
| `PINT_IE` (`0x83c0`) | bit n: source n on |
| `PINT_MODE0` (`0x83c4`), `PINT_MODE1` (`0x83c8`) | kind of event, one bit each in both: mode 0 = 0, 1; mode 1 = 1, 1; mode 2 = 0, 0; mode 3 = 1, 0. Edges and levels, which is which ? |
| `PINT_PND` (`0x83cc`) | read 15:0: pending; write 1 << (n + 16): acknowledge |

## Example

An output and an input, in assembler. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros. Bank B's registers are those of the table + 4.

```
# The lamp (torch) on: PB0 the program's, an output, high
    setb    GPIOB, 1                # the level first: high
    setb    GPIOB_USE, 1             # in use
    clrb    GPIOB_FEN, 1            # the program's
    clrb    GPIOB_140, 1
    clrb    GPIOB_DIR, 1            # direction: output
    clrb    GPIOB_FORCEH, 1         # no force
    clrb    GPIOB_FORCEL, 1
    clrb    GPIOB_PU, 1             # no pulls
    clrb    GPIOB_PD, 1

# PB3, a pin with no use known on this camera: an input with its pull-up. Its level to r5
    setb    GPIOB_USE, 8
    clrb    GPIOB_FEN, 8
    clrb    GPIOB_140, 8
    setb    GPIOB_DIR, 8            # direction: input
    clrb    GPIOB_FORCEH, 8
    clrb    GPIOB_FORCEL, 8
    setb    GPIOB_PU, 8             # pull-up on
    clrb    GPIOB_PD, 8             # pull-down off
    wait    1                       # the pull-up takes a moment
    l.mfspr r5, r0, GPIOB           # the pins of bank B as they are
    l.srli  r5, r5, 3
    l.andi  r5, r5, 1               # 1: PB3 is high
```

Run in an emulator of this camera: PB0 read high afterwards, r5 was 1, and its log had no complaint.
**Run on the camera**: the same, and the lamp lit. Without the wait r5 was 0: a pin read in the next
instruction does not follow its pull-up yet (M).

## Traps

- On this board **a wrong pin can heat the print head or drive the motor**: read [what must not be done](../camera/board.md#what-must-not-be-done) first.
- Pins keep what the program before left.

**Sources.** [The pins on the other cameras](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/gpio.md), by [matu6968](https://github.com/matu6968/appotech-sdk); [where the routines are in the original firmware](../../../re/reference-sources.md).
