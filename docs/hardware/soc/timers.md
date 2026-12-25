# Timers

Four timers of the same layout, a free counter, and the watchdog ([clocks-power.md](clocks-power.md#watchdog)). The real-time clock is in the power chip ([../camera/power.md](../camera/power.md#the-clock)).

| Timer | Control | Count | Period | Compare | Status | Line | Used for |
|---|---|---|---|---|---|---|---|
| 0 | `0x9800` | `0x9804` | `0x9808` | `0x980c` | `0x98a8` | 0 | **32768 Hz clock**, started by the ROM; every driver of ours counts time with it. Leave it |
| 1 | `0x9810` | `0x9814` | `0x9818` | `0x981c` | `0x98ac` | 1 | free in our programs |
| 2 | `0x9820` | `0x9824` | `0x9828` | `0x982c` | `0x98b0` | 2 | starts a picture at its moment, by interrupt ([lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs)) |
| 3 | `0x9830` | `0x9834` | `0x9838` | `0x983c` | `0x98b4` | 3 | free; measures cycles in our tests |

Sources: stock `0x02029040`–`0x02029950` (F), [cpu.md](../../../re/cpu.md) (M).

## Control

| Bits | Meaning | Known |
|---|---|---|
| 0 | with bit 3: counts and interrupts. The stock firmware sets and clears the two together | F |
| 1 | pulse output, in place of the two | F |
| 3 | see 0 | F |
| 5 | set in `721`, clear in `701`: unknown | ? |
| 10:8 | 7 for timer 0: the 32768 Hz oscillator; 0: the CPU's clock | M for these two |
| 13:11 | divider: 2 to the power of n, up to 128 | M up to 8, F |

The counter goes from 0 up to the period, then starts again. The period register holds the number of steps less one; 16 bits (the stock firmware refuses more).

## Timer 0, the time

`0x9804`, 14 bits (`& 3fff`), 32768 steps a second: it turns over **every half second**, so a program must look at it at least that often to count longer times. Subtract modulo 16384.

After a power-on the control register takes a write only after a while: write `721` until it reads back (F, M: [clock.rs](../../../rust-sdk/jt5295/src/clock.rs)).

## A regular interrupt, or a stop watch

As the stock firmware does (`0x020290a4`), f times a second from timer n:

1. Gate: clear bit 10 + n of `0x8840`.
2. Control = `3809` (divider 128).
3. Period = 144,000,000 / f / 128 − 1, at most `ffff`: f from 18 up.
4. Count = 0. Line n on ([interrupts.md](interrupts.md)).

In the handler write the status register with bit 5 set. To stop: clear bits 0 and 3.

To count CPU cycles: control `0009`, period `ffff`, read the count before and after; it turns over after 455 us (M).

## Pulse output

Stock `0x02029428(timer, choice, frequency, duty)`; not tried by us (F). Period = 144 MHz / 2 / f − 1, compare = duty x period / 100, status = `30`, control = `802`, and the choice of a pin in selector 11 − n ([gpio.md](gpio.md#what-is-routed-where)). Nothing on this camera is known to use it.

## Free counter

32 bits: `0x9900` = `42` clears and starts it, `40` stops it; `0x9904` = `ffffffff` its limit; `0x9908` the count (F, `0x0202939c`). The stock firmware gives up a wait at `2aea53ff`, which is 5 s at 144 MHz: so it
probably counts the CPU's clock (I). It turns over after 30 s.

## Traps

- A count read just after a write to the timer may still be the old one: not looked into.
- Reading a timer takes 2 cycles, an interrupt from it comes at least 0.06 us later.
- Changing the CPU's clock changes timers 1 to 3 and the free counter, not timer 0.
