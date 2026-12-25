# Pins

Five banks, A to E, of 16 pins; which of the 80 leave the chip's package is not known. What each does on this camera: [../camera/board.md](../camera/board.md). Sources: stock routines `0x020281dc`–`0x02028740` (F), our
[gpio.rs](../../../rust-sdk/jt5295/src/gpio.rs), which works on the camera (M), [soc/gpio.md](../../../re/soc/gpio.md) (O).

## Registers of a bank

At the address + 0, 4, 8, `c`, `10` for A to E. Bit n is pin n.

| Address | Name here | 1 means | Known |
|---|---|---|---|
| `0x8000` | level | read: the pin is high. Written: drive high | M |
| `0x8040` | direction | input | M |
| `0x8080` | pull-up | on | F |
| `0x80c0` | pull-down | on | F |
| `0x8100` | peripheral | set for pins of a peripheral, cleared for the program's | F, role ? |
| `0x8140` | | cleared for the program's pins | F, ? |
| `0x8180` | | its stock routine is not called | ? |
| `0x81c0`, `0x8200` | force high, force low | the pin is held so whatever the level register says; seen with an LED on another camera | O |
| `0x8380` | in use | set for every pin that is set up, the program's or a peripheral's that needs it | F |

The strength of the pulls and of the outputs is unknown.

**A pin of the program's**, as the stock firmware does it (`0x0203300c`): set the bit in `0x8380`; clear it in `0x8100` and `0x8140`; direction; clear the two forces; pulls. For an output write the level first, so that it never shows the other one.

A read, change and write of a level register touches its 15 neighbours too: reading gives the state of the pins, not what was written. For an output with a heavy load the two may differ (I).

## What is routed where

Each function that can be on several pins has a selector, a field that takes the number of a choice (stock table `0x0206a26c`, routine `0x02027f98(selector, choice)`). 0 is "nowhere" where known.

| Selector | Field | Function | Choices seen |
|---|---|---|---|
| 0 | `0x8340` 19:15 | ? | |
| 1 | `0x8340` 14:10 | ? | |
| 2 | `0x8340` 9:5 | UART output | 6: PA7 |
| 3 | `0x8340` 4:0 | UART input | 0 by the stock firmware |
| 4 | `0x8344` 24:22 | ? | |
| 5 | `0x8344` 21:20 | flash | 1: PA8, PA10, PA11; 2: chip select PA9 |
| 6 | `0x8344` 19:17 | ? | |
| 7 | `0x8344` 16 | SD card | 1: PA0, PA1, PA2 (and PA3, PE10, PE11 with four lines) |
| 8, 9, 10, 11 | `0x8344` 15:12, 11:8, 7:4, 3:0 | pulse outputs of timers 3, 2, 1, 0 | 1 to 10 exist; pins in the stock routine `0x02029428` |
| 12 | `0x8348` 20 | ? | |
| 13 | `0x8348` 19:17 | ? | |
| 14 | `0x8348` 16:14 | parallel output | 1: PC5–10, PE1–4; 7: PD4–13 |
| 15 | `0x8348` 11:10 | sensor clock | 2: PD10 |
| 16 | `0x8348` 9:6 | screen | 13: PC5–12, PE1–4 |
| 17 | `0x8348` 5:3 | second I2C | 7: PD0, PD1 |
| 18 | `0x8348` 2:0 | I2C | 3: PD13, PD15 |

(F.) Besides the selector a peripheral's pin needs its bit in `0x8100` and its direction in `0x8040`: the block does not do it.

The sensor's data pins (PD2–9, 11, 12, 14) have no selector that we know of.

## Pin interrupts

Read in the stock firmware (F, `0x020288ac`–`0x02028a98`); not tried. Line 7, 16 sources, one handler each in a table at RAM `0x02081284`. **Which pin is source n is not known.**

| Register | Meaning |
|---|---|
| `0x83c0` | bit n: source n on |
| `0x83c4`, `0x83c8` | kind of event, one bit each in both: mode 0 = 0, 1; mode 1 = 1, 1; mode 2 = 0, 0; mode 3 = 1, 0. Edges and levels, which is which ? |
| `0x83cc` | read 15:0: pending; write 1 << (n + 16): acknowledge |

## Examples

Lamp on (PB0, active high):

```
0x8384 |= 1;  0x8104 &= ~1;  0x8144 &= ~1        # the program's pin
0x8004 |= 1                                      # high
0x8044 &= ~1                                     # output
0x81c4 &= ~1; 0x8204 &= ~1; 0x8084 &= ~1; 0x80c4 &= ~1
```

## Traps

- On this board **a wrong pin can heat the print head or drive the motor**: read [what must not be done](../camera/board.md#what-must-not-be-done) first.
- Pins keep what the program before left, also over a start from RAM.
