# Power, clock, lamp

Supplies, backlight and time of day are in a small power management chip, the **PMIC**, that the main chip talks to on a serial bus. Which part it is, or whether it shares the main chip's package, is not known.

## The bus

`PMIC_CON` (`0x88e0`) control, `PMIC_DATA` (`0x88ec`) data (M). Clear bit 17 of `CLK_GAT0` (`0x8840`) (its clock gate) and set bit 6 of `PMIC_CON` once. **After a reset the clock gate is already open** ([soc/clocks-power.md](../soc/clocks-power.md#clock-gates)), so the bus answers before that write; the write is for a program that comes after one that closed it. Then for a command:

1. Set `0x140` in `PMIC_CON` (`0x88e0`): selected. (If bit 8 was already set, another command is under way.)
2. For each byte: write it to `PMIC_DATA` (`0x88ec`), wait until bit 3 of `PMIC_CON` is 0 (at most 5 ms), read `PMIC_DATA` for the answer. To read a byte send 0.
3. Clear bit 8 of `PMIC_CON`: done.

Commands are the first byte:

| Command | Meaning |
|---|---|
| `0x40`–`0x5a`, even | read that register: one byte follows |
| the same + 1 | write it: one more byte |
| `0x51` | the alarm's time: write; four bytes, high byte first (F). `0x50` would read it back by the pattern of the registers (I): the cameras as sold never read it, and it was not tried |
| `0x52`, `0x53` | the chip's memory: read, write; then an address, then bytes |
| `e0`, `f0` | the clock: read, set; four bytes, high byte first |

**One command to a selection**: every exchange seen to work on the camera (M) was steps 1 to 3 with one command between them. What the chip does with the bytes of a second command sent before step 3
is not known (?).

To change bits of a register: read it, change, write. That is **two commands, each with its own select and deselect**:

1. Step 1; send the register's number (`0x54`, say), then send 0 and keep the answer; step 3.
2. Step 1 again; send the number + 1 (`0x55`), then the changed value; step 3.

## Registers

| Register | Known |
|---|---|
| `0x40` | bits 1, 2, 4: keeps the camera on, supplies. `0x06`, then bit 4; `0x02` to turn off (F M) |
| `0x42` | `e0` is written at start and end (F, ?); it reads `0x50` before and after (M) |
| `0x44` | `0x00` on; `0x10` before turning off (F, ?) |
| `0x54` | bit 0 set at the start; **bit 5** the divider that brings the battery to ADC channel 9; **bit 6 the backlight** (F M) |
| `0x58` | bit 3 set at the start; bits 0 and 5 (`0x21`) arm the alarm (F). It reads `0c` when running (M); what bit 2 is, is not known (?) |
| `5a` | `0x08` at the start (F, ?) |

Voltages and which supply feeds what: unknown.

## Example: a register read and written

The backlight on: register `0x54` read, bit 6 set, written back, each in a command of its own. It takes as given [the start-up of the examples](../soc/programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros.

```
    clrb    CLK_GAT0, CLK_GAT0_PMIC # the bus's clock gate, bit 17
    setb    PMIC_CON, PMIC_CON_EN   # once
    l.addi  r5, r0, 0x54
    l.jal   pmic_read               # register 0x54, to r6
    l.ori   r6, r6, 0x40            # bit 6, the backlight
    l.jal   pmic_write              # and back
    l.j     pmic_end

pmic_read:                          # the register's number in r5; its value comes in r6
    l.or    r8, r9, r0
    setb    PMIC_CON, PMIC_CON_EN | PMIC_CON_SEL # 1: selected
    l.or    r3, r5, r0              # 2: the command, which is the number
    l.jal   pmic_byte
    l.addi  r3, r0, 0               #    0 sent, to read the answer
    l.jal   pmic_byte
    l.or    r6, r3, r0
    clrb    PMIC_CON, PMIC_CON_SEL  # 3: done
    l.jr    r8
pmic_write:                         # the register's number in r5, the value in r6
    l.or    r8, r9, r0
    setb    PMIC_CON, PMIC_CON_EN | PMIC_CON_SEL # 1: selected again: a command of its own
    l.addi  r3, r5, 1               # 2: the command, which is the number + 1
    l.jal   pmic_byte
    l.or    r3, r6, r0              #    the value
    l.jal   pmic_byte
    clrb    PMIC_CON, PMIC_CON_SEL  # 3: done
    l.jr    r8
pmic_byte:                          # sends r3; the answer comes in r3
    l.mtspr r0, r3, PMIC_DATA
1:  l.mfspr r3, r0, PMIC_CON        # until bit 3 is 0; give this wait an end, 5 ms
    l.andi  r3, r3, PMIC_CON_BUSY
    l.sfnei r3, 0
    l.bf    1b
    l.mfspr r3, r0, PMIC_DATA
    l.jr    r9
pmic_end:
```

Run in an emulator of this camera: its PMIC's register `0x54` went from `0x21` to `0x61` and its
backlight came on.
**Run on the camera**: bit 6 of register `0x54` read 1 afterwards.

## Turning on

The program that is the first to run after power-on must secure the supplies, **before anything that takes time**: until then only the finger on POWER keeps the camera on, and after a start by the alarm or the
cable nothing does. In this order (F: the order of the cameras as sold; M: cameras whose flash holds a program that does these writes start and stay on):

| Step | Write | |
|---|---|---|
| 1 | PA9 low, an output; then PB6 low, an output | the print head: [printer.md](printer.md#pins) |
| 2 | set bit 6 of `PMIC_CON` (`0x88e0`) | the bus |
| 3 | register `0x40` = `0x06` | keeps the camera on |
| 4 | `0x42` = `e0`; `0x44` = `0x00` | |
| 5 | set bit 3 of `0x58`; set bit 4 of `0x40`; `5a` = `0x08` | supplies |
| 6 | clear bit 17 of `CLK_GAT0` (`0x8840`); `PMIC_CON` = `0x240`; `PMIC_CPND` (`0x88e4`) = 7 | the bus's clock gate; clears a pending alarm: read bit 1 of `PMIC_CON` before, to know of it |
| 7 | set bits 7:5 of `0x42`; `0x54` = `0x01`; set bit 5 of `0x54` | bit 6 of `0x54`, the backlight, stays off until the screen has a picture |
| 8 | set bit 15 of `PWR_CON0` (`0x8868`); bits 14:13 of `PWR_CON0` = 2; wait 40 ms | analog supplies of the main chip ([soc/clocks-power.md](../soc/clocks-power.md#analog-supplies-of-the-chip)) |
| 9 | `PWR_CON0`: bits 4:0 = `0x10` (hexadecimal: bit 4 alone), then set bit 5 | the sensors' supply; 525 ms before a sensor answers |
| 10 | `PWR_CON1` (`0x886c`): set `0x1000` (bit 12); then set `281f` (bits 13, 11 and 4:0) | the microphone's analog stage. The cameras as sold set `2c1f` in the second write: the extra bit, 10, is the screen's reset line, which that puts high; leave it to the [screen's set-up](screen.md#set-up) |

**A program that uses less** (no sensor, no microphone, no screen, no PSRAM): steps 1 to 3 it needs whatever it does, for the head's pins, the bus and the write that keeps the camera on. By what they supply, step 9 is only for the sensors
and step 10 only for the microphone (I), and the PSRAM [has its own start](../soc/ram.md), whose first write is step 8's field (bits 14:13 of `PWR_CON0` = 2). **Whether any step can be left out is not known**: the ten were only ever done together (M), and what
steps 4, 5 and 7 supply is not known ([open questions](../open-questions.md#clocks-power)). Do all ten.

### Example: turning on

The ten steps. It takes as given r0 = 0, a stack, the macros and the routine `delay` of [the start-up of the examples](../soc/programs.md#the-start-up-of-the-examples), and the routines `pmic_read` and `pmic_write` of [the example above](#example-a-register-read-and-written).
It is for the program that runs first after power-on, whose code is then in on-chip RAM and whose clock is not yet 144 MHz: the one wait here, counted for 144 MHz, comes out longer, which does no harm.

```
    .macro  pmic number, value              # a register of the PMIC = value
    l.addi  r5, r0, \number
    l.addi  r6, r0, \value
    l.jal   pmic_write
    .endm
    .macro  pmic_set number, bits           # set bits of a register of the PMIC
    l.addi  r5, r0, \number
    l.jal   pmic_read
    l.ori   r6, r6, \bits
    l.jal   pmic_write
    .endm
    clrb    GPIOA, 0x200                    # 1: PA9 low, an output (soc/gpio.md: the level first)
    setb    GPIOA_USE, 0x200
    clrb    GPIOA_FEN, 0x200
    clrb    GPIOA_140, 0x200
    clrb    GPIOA_DIR, 0x200
    clrb    GPIOA_FORCEH, 0x200
    clrb    GPIOA_FORCEL, 0x200
    clrb    GPIOB, 0x40                     #    then PB6 low, an output
    setb    GPIOB_USE, 0x40
    clrb    GPIOB_FEN, 0x40
    clrb    GPIOB_140, 0x40
    clrb    GPIOB_DIR, 0x40
    clrb    GPIOB_FORCEH, 0x40
    clrb    GPIOB_FORCEL, 0x40
    setb    PMIC_CON, PMIC_CON_EN           # 2
    pmic    0x40, 0x06                      # 3: the camera stays on
    pmic    0x42, 0xe0                      # 4
    pmic    0x44, 0x00
    pmic_set 0x58, 0x08                     # 5
    pmic_set 0x40, 0x10
    pmic    0x5a, 0x08
    l.mfspr r7, r0, PMIC_CON                # 6: bit 1 of r7: started by the alarm
    clrb    CLK_GAT0, CLK_GAT0_PMIC
    wr      PMIC_CON, PMIC_CON_EN | PMIC_CON_SECIE
    wr      PMIC_CPND, 7
    pmic_set 0x42, 0xe0                     # 7
    pmic    0x54, 0x01
    pmic_set 0x54, 0x20
    setb    PWR_CON0, PWR_CON0_OUT3EN       # 8
    field   PWR_CON0, PWR_CON0_OUT3LVL, 2 << PWR_CON0_OUT3LVL_POS
    wait    40
    field   PWR_CON0, PWR_CON0_OUT0LVL, 0x10 # 9: the level, then bit 5
    setb    PWR_CON0, PWR_CON0_OUT0EN
    setb    PWR_CON1, 0x1000                # 10
    setb    PWR_CON1, 0x281f
```

Run in an emulator of this camera, in a program that the BootROM loaded from a flash image to
on-chip RAM in a chip just reset: its PMIC then held `0x16` in register `0x40`, `e0` in `0x42`,
`0x00` in `0x44`, `0x21` in `0x54`, `0c` in `0x58` (`0x04` before) and `0x08` in `5a`,
and the emulator, which says so when a program from the flash has not secured the supplies after a
second, said nothing.
**Run on the camera**, in a program loaded over USB, so with the supplies on already: the same six
values. That a camera just switched on stays on with it is therefore not shown.

Steps 3 to 5 are written through the bus before step 6 clears its clock gate bit: after a reset the gate is open already, so the bus answers (F M) and step 6 changes nothing there. This does not contradict [the bus](#the-bus) above. What `0x42`, `0x44`, `5a` and bit 0 of `0x54` do is not known; they are written as
given. To see whether it was done already (a program loaded over USB after another one): bits 1, 2 and 4 of `0x40` and bit 3 of `0x58` are all set.

Whether the PSRAM must be started before or after this does not matter to either; the cameras as sold start the PSRAM first, which takes a fraction of a second during which POWER is still held.

**What turns the camera on** (M):

| | |
|---|---|
| POWER pressed | yes |
| cable plugged into a computer while the camera is off | yes |
| cable left in, camera switched off | stays dark; then POWER turns it on, and so does unplugging and plugging in again |
| alarm of the clock | yes |

How a program can tell which of these it was: [soc/boot.md](../soc/boot.md#which-way-was-it-started).

## Turning off

Wait until POWER is let go, else it starts again. Stop the watchdog. Backlight off, head supply off. Clear bit 5 of `0x54`; `0x44` = `0x10`; `0x42` = `e0`; `0x40` = `0x02`; then loop for ever (M). With the cable in, the supply may stay and the CPU go on running: the program should then stay dark and wait. The reset button in its hole works when nothing else does.

### Example: turning off

It takes as given [the start-up of the examples](../soc/programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, and the routines `pmic_read` and `pmic_write` of [the example above](#example-a-register-read-and-written), with the bus set up as there. POWER has been let go ([keys.md](keys.md)).

```
    wr      WDT_CON, WDT_CON_STOP   # the watchdog stopped
    clrb    GPIOB, 0x40             # the print head's supply off: PB6 low
    l.addi  r5, r0, 0x54
    l.jal   pmic_read
    l.andi  r6, r6, 0x9f            # the backlight off (bit 6), and bit 5 cleared
    l.jal   pmic_write
    l.addi  r5, r0, 0x44
    l.addi  r6, r0, 0x10
    l.jal   pmic_write
    l.addi  r5, r0, 0x42
    l.addi  r6, r0, 0xe0
    l.jal   pmic_write
    l.addi  r5, r0, 0x40
    l.addi  r6, r0, 0x02
    l.jal   pmic_write
off:
    l.j     off                     # for ever: with the cable in, the CPU may go on
```

Run in an emulator of this camera: its PMIC took the four writes in this order and the camera went off
at the last. **Run on the camera**, the cable in: the screen went dark and the camera stayed off USB.

## The clock

The real-time clock (RTC): a count of seconds in the PMIC, 32 bits; what second 0 stands for is the program's choice (the cameras as sold count from the start of 2000). **It goes on while the camera is off** (M: a camera never set had
counted on through months of power-offs).

- Read: command `e0`, four bytes, high first (M). Set: `f0`, four bytes, high first (M:
  the count goes on from there).
- The chip's memory (commands `0x52`, `0x53`) keeps its contents too. It is free for a program's own marks; the cameras as sold keep at 0 to 3 a copy of the alarm, at 4 to 7 the text `RTC` and a zero written when the
  count was set (a way to know that the time was ever set), and at 8 the byte `aa`. How many bytes there are is not known.
- **Alarm**: time with `0x51`, armed by `0x21` in register `0x58`; bit 1 of `PMIC_CON` (`0x88e0`) says that it is pending, and `PMIC_CPND` (`0x88e4`) = 7 clears it. It turns the camera on (M). Whether the bit can still be read after that start is not known: compare the times as well. The bit alone does not mean an alarm: it was found set by a program started from the RAM with none ringing (M).

How well it keeps time, and how long it lasts with an empty battery, was not measured.

## Battery

3.7 V, 1300 mAh by the label. Its level (F: the arithmetic and the numbers of the cameras as sold; **not tried on a camera** by a program written from this):

1. Bit 5 of `0x54` on; bit 15 of `PWR_CON0` (`0x8868`) on; wait 33 ms or more.
2. Mean of 16 readings of ADC channel 9 (battery) and of channel 11 (reference).
3. Millivolts = 2 x (channel 9 x reference / channel 11) + 20. The reference is a number of each chip: bits 6:0 of the second [factory word](../soc/clocks-power.md#factory-words) (probably eFuse), plus 737; 800 if those bits are 0.
   The BootROM leaves that word at on-chip `0x4fa8` (804 on the one camera read).
4. Five levels, from 3600, 3662, 3740, 3852 and 3984 mV up, with 30 mV of play before a level changes.

**External power**: bit 21 of `PMIC_CON` (`0x88e0`) (F). Charging goes by itself; no program is known to take part, nor to see when it is done.

## Lamp and status LED

- **Lamp**: PB0, high = lit (M). It is the light that a phone calls its flash or torch; "flash" in these pages is always the memory. On or off; steps could be made by the program, or by [timer 0's PWM output](../soc/timers.md#pwm-output), which can be routed to PB0 (F, not tried).
- **Status LED, blue**: PA7, high = lit (M). Shared with the paper sensor and the UART: text sent on it makes it flicker.
- **Status LED, red**: no pin or register is known to drive it. It is usually lit while USB is plugged in and off otherwise, **but it has been seen off with USB plugged in** (M, by the owner of a camera), so it is not simply wired to the USB supply. Probably a charging light (I).

**Sources.** [A start from the flash compared with the original firmware's](../../../re/cold-start.md); [where the routines are in the original firmware](../../../re/reference-sources.md).
