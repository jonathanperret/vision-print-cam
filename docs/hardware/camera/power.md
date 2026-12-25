# Power, clock, lamp

Supplies, backlight and time of day are in a small **power chip** that the main chip talks to on a serial bus. Which part it is, or whether it shares the main chip's package, is not known. Ours: [pm.rs](../../../rust-sdk/jt5295/src/pm.rs), [cold.rs](../../../rust-sdk/jt5295/src/cold.rs), [end.rs](../../../rust-sdk/jt5295/src/end.rs).

## The bus

`0x88e0` control, `0x88ec` data (F `0x0202a668`, `0x0202a854`, `0x0202a8dc`; M). Set `140` in `0x88e0`: selected. For each byte: write it to `0x88ec`, wait until bit 3 of `0x88e0` is 0 (at most 5 ms), read `0x88ec` for the answer (send 0 to read). Clear bit 8: done.

Commands are the first byte:

| Command | Meaning |
|---|---|
| `40`–`5a`, even | read that register |
| the same + 1 | write it: one more byte |
| `50`, `51` | the alarm's time: read, write; four bytes |
| `52`, `53` | the chip's memory: read, write; then an address, then bytes |
| `e0`, `f0` | the clock: read, set; four bytes, high byte first |

## Registers

| Register | Known |
|---|---|
| `40` | bits 1, 2, 4: keeps the camera on, supplies. `06`, then bit 4; `02` to turn off (F M) |
| `42` | `e0` at start and end (F, ?) |
| `44` | `00` on; `10` before turning off (F, ?) |
| `54` | bit 0 set at the start; **bit 5** the divider that brings the battery to ADC channel 9; **bit 6 the backlight** (F M) |
| `58` | bit 3 set at the start; bits 0 and 5 (`21`) arm the alarm (F) |
| `5a` | `08` at the start (F, ?) |

Voltages and which supply feeds what: unknown.

## Turning on

Any program that is the first to run must secure the supplies, else the camera goes off when POWER is let go (F M):

`40` = `06`; `42` = `e0`; `44` = `00`; bit 3 of `58`; bit 4 of `40`; `5a` = `08`; open gate 17; `0x88e0` = `240`; `0x88e4` = 7; `42` with `e0` set; `54` = `01`; bit 5 of `54`. Then selector 0 for the sensors. A program loaded into RAM finds it done. In our library the start of every program does it (`cold.rs`).

**What turns the camera on** (M, seen 2026-12-25 with our application in the flash, but the alarm: seen with a test program):

| | |
|---|---|
| POWER pressed | yes |
| cable plugged into a computer while the camera is off | yes |
| cable left in, camera switched off | stays dark; then POWER turns it on, and so does unplugging and plugging in again |
| alarm of the clock | yes |

How a program can tell which of these it was: [soc/boot.md](../soc/boot.md#which-way-was-it-started).

## Turning off

Wait until POWER is let go, else it starts again. Stop the watchdog. Clear bit 5 of `54`; `44` = `10`; `42` = `e0`; `40` = `02` (M). In this camera's stock firmware: `0x0200c7b4`–`0x0200c840`, which first closes the clock gates and does `54`, `44`, `42`, `40` (F). `0x0200ad7c`, which some of our comments give, is the place in another camera's firmware. With the cable in, the supply may stay and the CPU go on running: the program should then stay dark and wait. The reset button in its hole works when nothing else does.

## The clock

A count of seconds in the power chip. The stock firmware counts from the start of 2000. **It goes on while the camera is off** (M: it read 13 June 2000 on a camera never set, after months of power-offs). Ours: [apx/clock.rs](../../../rust-sdk/apx/src/clock.rs).

- Read `e0`, set `f0` (the setting: emulator only by us; F `0x0202ad00`).
- The chip's memory keeps too: at 0 to 3 a copy of the alarm, at 4 to 7 the mark `RTC` and 0 written when the count was started (without it, take the time as not set), at 8 a mark of the bootstrap's.
- **Alarm**: time with `51`, armed by `21` in register `58`; bit 1 of `0x88e0` says that it is pending, and `0x88e4` = 7 clears it. It turns the camera on (M). Whether the bit can still be read after that start is not known: compare the times as well.

How well it keeps time, and how long it lasts with an empty battery, was not measured.

## Battery

3.7 V, 1300 mAh by the label. Its level (F `0x020026ec`; ours, [battery.rs](../../../rust-sdk/jt5295/src/battery.rs), **ran in the emulator only**):

1. Bit 5 of `54` on; bit 15 of `0x8868` on; wait 33 ms or more.
2. Mean of 16 readings of ADC channel 9 (battery) and of channel 11 (reference).
3. Millivolts = 2 x (channel 9 x calibration / channel 11) + 20, with the word at `0x1fec` left by the bootstrap.
4. Levels from 3600, 3662, 3740, 3852, 3984 mV, with 30 mV of play.

**External power**: bit 21 of `0x88e0` (F). Charging goes by itself; no program is known to take part, nor to see when it is done.

## Lamp and status LED

- **Lamp**: PB0, high = lit (M). On or off; steps could be made by the program or by a timer's pulse output, not tried.
- **Status LED, blue**: PA7, high = lit (M). Shared with the paper sensor and the UART: a log sent on it makes it flicker.
- **Status LED, red**: not driven by any program that we know of. It is usually lit while USB is plugged in and off otherwise, **but it has been seen off with USB plugged in** (M, by the owner of a camera), so it is not simply wired to the USB supply. Probably a charging light (I).
