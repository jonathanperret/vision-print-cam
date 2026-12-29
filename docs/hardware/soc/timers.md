# Timers

Four timers of the same layout, a free-running counter, and the watchdog ([clocks-power.md](clocks-power.md#watchdog)). The real-time clock is in the PMIC ([../camera/power.md](../camera/power.md#the-clock)).

| Timer | Control | Count | Period | Compare | Status | Line | Used for |
|---|---|---|---|---|---|---|---|
| 0 | `TMR0_CON` (`0x9800`) | `TMR0_CNT` (`0x9804`) | `TMR0_PR` (`0x9808`) | `TMR0_CMP` (`0x980c`) | `TMR0_STA` (`0x98a8`) | 0 | the one that can count the **32768 Hz oscillator**: the clock for times |
| 1 | `TMR1_CON` (`0x9810`) | `TMR1_CNT` (`0x9814`) | `TMR1_PR` (`0x9818`) | `TMR1_CMP` (`0x981c`) | `TMR1_STA` (`0x98ac`) | 1 | free |
| 2 | `TMR2_CON` (`0x9820`) | `TMR2_CNT` (`0x9824`) | `TMR2_PR` (`0x9828`) | `TMR2_CMP` (`0x982c`) | `TMR2_STA` (`0x98b0`) | 2 | free; its interrupt was used to start a picture at a chosen moment (M) |
| 3 | `TMR3_CON` (`0x9830`) | `TMR3_CNT` (`0x9834`) | `TMR3_PR` (`0x9838`) | `TMR3_CMP` (`0x983c`) | `TMR3_STA` (`0x98b4`) | 3 | free; used to count cycles (M) |

## Control

| Bits | Meaning | Known |
|---|---|---|
| 0 | with bit 3: counts and interrupts. Set and clear the two together; bit 0 alone also counts (F: the ROM's `0x701`) | F |
| 1 | PWM output, in place of the two | F |
| 3 | see 0 | F |
| 5 | read only: does not follow what is written; 1 on a camera that has been running (M), perhaps "the crystal has settled" (I) | M I |
| 10:8 | 7 for timer 0: the 32768 Hz oscillator; 0: the CPU's clock | M for these two |
| 13:11 | divider (prescaler): 2 to the power of n, up to 128 | M up to 8, F |

The counter goes from 0 up to the period, then starts again. The period register holds the number of steps less one; 16 bits.

## Timer 0, the time

`TMR0_CNT` (`0x9804`), 14 bits (`& 3fff`), 32768 steps a second: it turns over **every half second**, so a program must look at it at least that often to count longer times. Subtract modulo 16384.

**To start it**: clear bit 10 of `CLK_GAT0` (`0x8840`), set bit 24 of `CLK_CON0` (`0x8848`) (the oscillator), then control = `0x721` (or `0x700` then bit 0, as the ROM), period = `3fff`. **Do not wait for `0x721` to read back**: after a power-on bit 5 stays 0 for
a few tenths of a second (M: still 0 some 0.3 s after the counter was started), and the count is right without it (M). The oscillator runs when the count has moved; the ROM gives it 65535 looks to pass 32 (F).

## A regular interrupt, or a stop watch

f times a second from timer n (F; M with timers 2 and 3):

1. Clock gate: clear bit 10 + n of `CLK_GAT0` (`0x8840`).
2. Control = `0x3809` (divider 128).
3. Period = CPU clock / f / 128 − 1, at most `ffff`. At 144 MHz: 144,000,000 / f / 128 − 1, f from 18 up; 1124 for 1000 times a second. At 96 MHz, where a program started over USB runs: 96,000,000 / f / 128 − 1, f from 12 up; 749 for 1000 (M at 144 MHz; I at 96, by the formula).
4. Count = 0. Line n on ([interrupts.md](interrupts.md)).

In the handler write the status register with bit 5 set. To stop: clear bits 0 and 3.

To count CPU cycles: control `0x0009`, period `ffff`, read the count before and after; it turns over after 65536 cycles, 455 us at 144 MHz (M), 683 us at 96 MHz.

### Example: a regular interrupt

Timer 1, 1000 times a second. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.

```
    clrb    CLK_GAT0, CLK_GAT0_TMR1 # 1: timer 1's clock gate, bit 10 + 1
    wr      TMR1_CON, 0x3809        # 2: control, divider 128
    wr      TMR1_PR, 1124           # 3: period, 144,000,000 / 1000 / 128 - 1
    wr      TMR1_CNT, 0             # 4: count
# then line 1 on, with a handler: the example of interrupts.md, whose loop feeds the watchdog on every pass. In the handler:
#   wr      TMR1_STA, TMR1_STA_ACK  # timer 1's status, bit 5 (r3 saved before)
# and to stop:
#   clrb    TMR1_CON, TMR1_CON_EN | TMR1_CON_EN3 # bits 0 and 3
```

Run in an emulator of this camera, with [the example of interrupts.md](interrupts.md#example) after
it: its handler was entered 1000 times in 1.000 s.
**Run on the camera** the same way: 1000 times in 1.000 s.

## PWM output

Pulse width modulation: a square wave of frequency f on a pin, high for duty per cent of the time
(F; M for timer 0 on PB0 at 2000 Hz and 144 MHz, the rest not tried):

1. Clock gate: clear bit 10 + n of `CLK_GAT0` (`0x8840`).
2. Period = CPU clock / f / 2 − 1, at most `ffff`; compare = duty x period / 100. At 144 MHz that is 144,000,000 / f / 2 − 1, f from 1099 up; at 96 MHz 96,000,000 / f / 2 − 1, f from 733 up (F for the formula, in code that runs at 144 MHz; I at 96).
3. Control = `0x800`; count = 0; status = `0x30`; then set bit 1 of the control.
4. The pin: an output, and its choice in the timer's pin mux field ([gpio.md](gpio.md#what-is-routed-where)):

| Choice | Timer 0 (`PMUX_CON1` (`0x8344`) 3:0) | Timer 1 (7:4) | Timer 2 (11:8) | Timer 3 (15:12) |
|---|---|---|---|---|
| 1 | PA1 | PA1 | PA2 | PA3 |
| 2 | PA4 | PA5 | PA6 | PA9 |
| 3 | PB0 | PB4 | PC0 | PE1 |
| 4 | PB1 | PC3 | PE0 | PE9 |
| 5 | PB5 | PC10 | PE8 | PD2 |
| 6 | PB6 | PE7 | PD1 | |
| 7 | PC2 | PD0 | | |
| 8 | PE2 | | | |
| 9 | PE11 | | | |
| 10 | PD15 | | | |

### Example: PWM output

2000 Hz on PB0, the lamp, high a quarter of the time. Timer 0 is then no longer the clock for times. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, CPU clock 144 MHz as that start-up sets it.

```
    clrb    CLK_GAT0, CLK_GAT0_TMR0 # 1: timer 0's clock gate, bit 10
    wr      TMR0_PR, 35999          # 2: period, 144,000,000 / 2000 / 2 - 1
    wr      TMR0_CMP, 8999          #    compare, 25 x period / 100
    wr      TMR0_CON, 0x800         # 3
    wr      TMR0_CNT, 0
    wr      TMR0_STA, TMR0_STA_PWM
    setb    TMR0_CON, TMR0_CON_PWM  #    PWM output on
    setb    GPIOB_USE, 1             # 4: PB0 in use, the peripheral's, an output
    setb    GPIOB_FEN, 1
    clrb    GPIOB_DIR, 1
    field   PMUX_CON1, PMUX_CON1_TMR0, PMUX_CON1_TMR0_PB0 #    pin mux 11, timer 0 (bits 3:0) = 3, PB0
```

**Assembled, not run** to any effect in an emulator: its timers have no PWM output.
**Run on the camera**: the lamp was lit, and clearly dimmer than with PB0 simply high.

**The compare can be written while the output runs** (M): `TMR0_CMP` changed every 4 ms, from 0 to
nearly the period and back in 2 s, faded the lamp up and down smoothly. The compare went as the square
of the step, for the eye.

On this camera only **timer 0, choice 3** is of use: PB0, the lamp (torch), which is dimmed this way (M). **Most of the others are pins of the printer, its motor, the card, the screen or the sensors**
([../camera/board.md](../camera/board.md)): PA9 is the strobe that heats the head, PB6 its supply, PA3, PD0 and PE11 motor phases. Do not route a timer to them.

## Free-running counter

32 bits (F; not tried on a camera by a program written from this):

| Register | |
|---|---|
| `FRC_CON` (`0x9900`) | control: `0x42` runs, `0x40` stops, 0 before the set-up |
| `FRC_PR` (`0x9904`) | limit: `ffffffff` |
| `FRC_CNT` (`0x9908`) | the count; can be written |

**To start it**: `FRC_CON` (`0x9900`) = 0; `FRC_PR` (`0x9904`) = `ffffffff`; `FRC_CNT` (`0x9908`) = 0; `FRC_CON` = `0x42`. **To stop it**: `FRC_CON` = `0x40`. **To read it**: `FRC_CNT`. Code that uses it gives up a wait at `2aea53ff`, which is 5 s at 144 MHz: so it
probably counts the CPU's clock (I). It then turns over after 2^32 cycles: 30 s at 144 MHz, 45 s at 96 MHz.

### Example: the free-running counter

How long a piece of work takes. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros.

```
    wr      FRC_CON, 0              # start
    wr      FRC_PR, 0xffffffff
    wr      FRC_CNT, 0
    wr      FRC_CON, FRC_CON_RUN
    wait    10                      # the work to be timed
    l.mfspr r5, r0, FRC_CNT         # the count, to r5: CPU cycles, if it counts the CPU's clock
    wr      FRC_CON, FRC_CON_STOP   # stop
```

Run in an emulator of this camera, whose counter counts the CPU's clock: r5 was about 1,440,200
after the 10 ms, at 144 MHz: 1,440,000 for the turns of the wait, the rest for its other
instructions, a few more or less with where the code lies.
**Run on the camera**: 1,440,157.

## Traps

- A count read just after a write to the timer may still be the old one: not looked into.
- Reading a timer takes 2 cycles, an interrupt from it comes at least 0.06 us later.
- Changing the CPU's clock changes timers 1 to 3 and the free-running counter, not timer 0. **A program started over USB runs at 96 MHz, not 144** ([boot.md](boot.md#state-when-a-program-starts)): a period worked out for 144 MHz lasts one and a half times as long there.

**Sources.** [Timers and cycles, measured](../../../re/cpu.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
