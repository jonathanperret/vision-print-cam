# Hardware reference: the camera 211646 and its chip, the JT5295

For programmers who want to write code for this camera, or for another device with the same chip. It answers "which address, which bit, which pin, in which
order", and says for each answer how it is known.

The camera is a small handheld: one chip with a CPU at 144 MHz, 4 MiB of RAM and 2 MiB of flash, a 320 x 240 screen, seven keys, two image sensors, a
thermal printer, a memory card, USB, a loudspeaker and a microphone. The maker of the chip publishes nothing that we know of. Everything here was measured on a camera or
read in its firmware by the people of this project and of the ones it is built on.

**It stands on its own.** A page says what the hardware is and what to write to it, in which order, with the values: no program, library or firmware has to be read, called or
kept in the flash to use it. The one thing taken as given is the BootROM, which is part of the chip.

**To write a first program, read these before any other page**, in this order:

1. [soc/overview.md, "What a program needs"](soc/overview.md#what-a-program-needs): the six things every program does first. Two of them stop a program that skips them: the watchdog is already running and restarts the chip
   after 1.8 s, and on this camera one pin must be put low before the others are touched.
2. [soc/programs.md](soc/programs.md): the assembler to install, [a first program](soc/programs.md#a-first-program) to paste, and how to get it into the camera. A program loaded over USB runs at **96 MHz**, not at
   the 144 MHz of the camera in use: every divider depends on it.
3. [camera/screen.md, "The program"](camera/screen.md#the-program): a second complete program, which puts a picture on the screen. A known-good base for anything that draws.

Then the page of the part wanted, from the lists below, and [what must not be done](camera/board.md#what-must-not-be-done) before anything is tried on a camera.

## What is where

**The chip**: what is true of any JT5295.

| Page | Subject |
|---|---|
| [overview](soc/overview.md) | Specifications, block diagram, what a program needs |
| [cpu](soc/cpu.md) | Registers, instructions and their timing, caches, exceptions, waiting |
| [interrupts](soc/interrupts.md) | The lines, the two vectors, priorities, what a handler must save |
| [memory-map](soc/memory-map.md) | Every memory and what lies in it; how registers are reached |
| [ram](soc/ram.md) | The main RAM, a PSRAM: how it is started from its registers |
| [programs](soc/programs.md) | Building code for this CPU; the three ways to get a program into the camera |
| [boot](soc/boot.md) | BootROM, order of the sources, image header, state when a program starts, routines that can be called |
| [bootrom](soc/bootrom.md) | The whole BootROM as pseudocode: its variables, routines and tables |
| [clocks-power](soc/clocks-power.md) | Clocks, clock gating, resets, analog supplies, watchdog, using less power |
| [gpio](soc/gpio.md) | Pins, what is routed to them (pin mux), pin interrupts |
| [timers](soc/timers.md), [adc](soc/adc.md), [uart](soc/uart.md), [i2c](soc/i2c.md) | The small peripherals |
| [spi-flash](soc/spi-flash.md), [sd](soc/sd.md), [usb](soc/usb.md) | Flash, memory card, USB |
| [display](soc/display.md), [capture](soc/capture.md), [jpeg](soc/jpeg.md), [audio](soc/audio.md) | Screen, sensor input (camera interface), JPEG, sound |
| [copy](soc/copy.md) | Peripherals that move data: DMA copies, rotation, second SPI, parallel output, the run-length encoder at `0xd000` |
| [registers](soc/registers.md), [fields](soc/fields.md) | **Every register**, in the order of its number, with its name; the names of the fields ([how they are made](#names)) |

**The camera**: what is true of the model 211646. Another device with this chip has other pins and other parts.

| Page | Subject |
|---|---|
| [board](camera/board.md) | Parts, **pin table**, connectors, what must not be done |
| [screen](camera/screen.md), [keys](camera/keys.md), [sensors](camera/sensors.md), [printer](camera/printer.md) | The parts one works with |
| [power](camera/power.md) | PMIC and its clock, battery, turning on and off, lamp (torch), status LED |
| [flash](camera/flash.md) | The flash chip, and what a flash must hold for the camera to start |

[open-questions](open-questions.md): what is not known, and the test that would settle it.

## How things are written

- `0x8840` in the chip's pages is the number of a **special register** (SPR), not a memory address, wherever the text says register. Memory addresses have eight digits
  (`0x02000000`) or are named as such.
- Addresses from `0x100000` to `0x1069ff` are places in the **BootROM**, the same in every chip.
- **A number in code font is hexadecimal**, with or without `0x`: a value written to or read from a register, a mask, a command, an address added to another, a byte of data. `c` is twelve, `1f` thirty-one, `0x10` sixteen,
  `0x52081` is 335,873. **One made only of the digits 0 to 9 always has its `0x`**, so that it cannot be taken for a decimal number; one with a letter in it, or of a single digit, has none. Three places keep bare digits,
  and say so: bytes in a row (`00 00 01 3f`), blocks of code or data, and the first column of the [register table](soc/registers.md) and of the [list of register ranges](soc/memory-map.md#registers).
- A number with `0x` is a register's number where the text says register, an address where it has eight digits or is named as one, and a value otherwise ("`0xc818` = `0x52081`": register, then value).
- **Numbers in plain text are decimal**: bit numbers, counts, sizes, times, frequencies, and decimal values where a unit or the text says so ("= 71", "wait 40 ms").
- **"R = X" writes the whole register.** "Set X in R", "set bit n" and "OR X into R" read the register, OR, and write it back, keeping the other bits; "clear" likewise with AND NOT; "bits a:b of R = X" changes
  that field alone.
- Bits are numbered from 0, the lowest; `14:10` is the field from bit 14 down to bit 10. "Word" is 32 bits; everything is little endian.
- PA7 is pin 7 of bank A. "High" and 1 are the same.
- Memory maps have the highest address on top.
- *Loader*: the BootROM's USB mode. *Original firmware*: what the camera was sold with; "the cameras as sold" do what it does. It is named here only where a camera that still has it behaves in a way a programmer must know.

## Names

Every register has a name, and the fields and values a page tells the reader to set, clear, test or write have one too. **The names are ours**: no data sheet of this chip is public, and nothing here says what its maker calls
a register. They follow the common practice of chips of this kind, so that a name reads as it would elsewhere. **The number stays the key**: the [register table](soc/registers.md) is in the order of the numbers, a page gives the number beside
the name where it first names a register in a paragraph, a table row or a list of steps (`` `UART0_BAUD` (`0x9084`) ``), and the name alone after that.

- **A register whose role is known**, or inferred, is `PERIPHERAL_ROLE`: `UART0_BAUD`, `SPI0_CON`, `TMR2_PR`. Units of one kind are numbered from 0, as `TMR0` to `TMR3`; the two PLLs keep the numbers these pages give them. That a role is
  inferred is said in the table's *Known* column and on the peripheral's page, not in the name.
- **A register whose role is not known**, or only guessed, is `PERIPHERAL_xx`, its number less the first number of its peripheral, in hexadecimal: `LCD_60` is `0xa860`. Such a name says where the register is and nothing else. The registers
  of no single peripheral among the clocks and supplies (from `0x8800`) are `SYS_xx`, those among the pins (from `0x8000`) `GPIO_xxx`.
- **A register of no known peripheral** is `SPR_nnnn`, with its whole number: `SPR_2800`.
- **The USB core** (`USB0`) has the names of its maker's public manual behind the prefix: `USB0_POWER` is the `POWER` of the Mentor MUSB (G).
- **The JPEG peripheral** at `0xc000` (`JPEG0`) has its maker's own names behind the prefix, less their `JP`: `JPEG0_CON1` is `JPCON1` (F: the names stand in a text of the cameras' original firmware, which prints the
  registers under them). No public manual of this peripheral is known.

The roles end in the same few words:

| Ending | Role |
|---|---|
| `CON`, `CON0`… | control: what the peripheral does, on and off |
| `STA` | state, read; often acknowledged by writing to it |
| `PND` | events that are pending; `CPND`, or bits of the same register, clear them |
| `IE` | which events may interrupt |
| `BAUD` | a divider of a clock, of whatever bus |
| `DATA`, `RDATA`, `WDATA` | the data going through: both ways, read, written |
| `CNT`, `PR`, `CMP` | a count, its period, the value it is compared with |
| `ADR`, `LEN` | the address and the length of a block in memory; `SADR` and `DADR` for a source and a destination |
| `DIR`, `PU`, `PD` | of pins: direction, pull-up, pull-down |
| `CMD`, `ARG` | a command and its argument |

**Fields.** `REGISTER_FIELD` is the field's **mask**, in place: `UART0_CON_EN` is `0x10`, bit 4. `REGISTER_FIELD_POS` is the number of its lowest bit. `REGISTER_FIELD_VALUE` is one value of the field, already in place, to
OR in: `PMUX_CON0_UARTTX_PA7` is 6 << 5. `REGISTER_VALUE` is a value of the whole register: `WDT_CON_STOP` is `0x5500`. Only bits that are known have a name; a mask of bits that have none stays a number.

**Where they are.** [soc/registers.md](soc/registers.md) has each register's name, [soc/fields.md](soc/fields.md) the fields and values. [soc/jt5295.inc](soc/jt5295.inc) defines them all for the GNU assembler, one `.equ` a line, and is what the
examples of these pages include ([soc/programs.md](soc/programs.md#building-code-for-this-cpu)). All three are written from one file, [registers.toml](registers.toml), which other tools can read: the peripherals, and for each register its
number, name, what it is, how that is known and its fields. No reset value is in it, for none was ever read.

## Glossary

The usual term, and the name these pages use for it, where a search for the one would miss the other. "Taken to be" and "probably": the page says why.

| Usual term | In these pages | Page |
|---|---|---|
| Alternate function, pin multiplexing, pin mux, IOMUX | pin mux | [gpio](soc/gpio.md#what-is-routed-where) |
| Audio codec, DAC | codec | [audio](soc/audio.md) |
| Bootloader in ROM, USB download mode | loader | [boot](soc/boot.md#the-usb-loader) |
| Bus arbitration, bus priority | order of access to the RAM | [copy](soc/copy.md#order-of-access-to-the-ram) |
| Buttons, resistor ladder | keys | [keys](camera/keys.md) |
| Cache clean, flush | write back | [cpu](soc/cpu.md#caches) |
| Camera interface, DVP | sensor input | [capture](soc/capture.md) |
| Clock gating | clock gate; taken to be one | [clocks-power](soc/clocks-power.md#clock-gates) |
| Display controller, layers, OSD | compositor, overlays | [display](soc/display.md) |
| DMA between memories | DMA copy, DMA copy channels | [copy](soc/copy.md#dma-copy) |
| eFuse, OTP | factory words; probably | [clocks-power](soc/clocks-power.md#factory-words) |
| Flash LED, torch | lamp | [power](camera/power.md#lamp-and-status-led) |
| Flash memory, SPI NOR | flash | [flash](camera/flash.md), [spi-flash](soc/spi-flash.md) |
| Flash scrambling, encryption | the key | [spi-flash](soc/spi-flash.md#the-key) |
| GPIO, port | pins, bank (`GPIOA` to `GPIOE` in names) | [gpio](soc/gpio.md) |
| Interrupt request, IRQ | line | [interrupts](soc/interrupts.md) |
| JPEG codec, encoder, decoder | JPEG peripheral, second JPEG peripheral | [jpeg](soc/jpeg.md) |
| LCD controller, MCU or 8080 interface | screen controller | [display](soc/display.md) |
| LDO, regulator | supply output 0 to 3 (the chip's; probably), supplies (the PMIC's) | [clocks-power](soc/clocks-power.md#analog-supplies-of-the-chip), [power](camera/power.md) |
| PMIC, power management chip | PMIC | [power](camera/power.md) |
| Prescaler, baud rate register | divider (`BAUD` in names, for every bus) | [timers](soc/timers.md#control) |
| PSRAM, external RAM | PSRAM; taken to be one | [ram](soc/ram.md) |
| PWM | PWM output | [timers](soc/timers.md#pwm-output) |
| Rotator, 2D engine | rotation engine | [copy](soc/copy.md#rotation-engine) |
| RTC, real-time clock | the clock | [power](camera/power.md#the-clock) |
| Run-length encoding, RLE | run-length encoder, runs, packed data | [copy](soc/copy.md#run-length-encoder-at-0xd000) |
| Sleep, wait for interrupt, WFI | none known | [cpu](soc/cpu.md#waiting-and-using-less-power) |
| SRAM | on-chip RAM | [memory-map](soc/memory-map.md#on-chip-ram) |
| Stride, pitch | bytes from line to line | [display](soc/display.md#from-picture-to-panel) |
| TE, tearing effect | TE line, TE event | [display](soc/display.md#tearing-or-when-to-send), [screen](camera/screen.md#timing) |
| Watchdog, WDT | watchdog; to feed it | [clocks-power](soc/clocks-power.md#watchdog) |

## How far to trust it

Each table or statement that matters has one or more of these letters.

| Letter | Means |
|---|---|
| **M** | **Measured** on this camera, or seen there: code that relies on it works there |
| **F** | **Read in the code** of this camera's original firmware or of its BootROM: the values and the order are what that code writes. The meaning given to them is ours |
| **O** | Measured by [matu6968](https://github.com/matu6968/appotech-sdk) on one of two **other cameras** with this chip, and not checked on this one: the *Action Vision* (one sensor, a screen of 220 x 176, no printer; not this camera, in spite of its name) and the *Silvergear 3222882* (two sensors, a printer). What these pages call measured or seen on another camera was so on one of those two |
| **I** | **Inferred**: it fits what is known, nobody has tried it |
| **G** | From a public manual (OpenRISC, MUSB, SD cards, the screen's controller): general knowledge, not checked here |
| **?** | **Unknown**, or the important part of it is |

What ran in an emulator only counts as not tried: an emulator does what its author believed.

This reference has one home for each fact, and holds only what is known now. How each was found, with dates, attempts and the places in the original firmware's code, is in the
research notes, which nobody needs to read to write a program; a page names its notes in its last line.

## Credits

What is marked O comes from the notes of matu6968 on the chip, in their C SDK, [appotech-sdk](https://github.com/matu6968/appotech-sdk) (MIT licence), and much of what is marked otherwise was first found there too: the letter says how a fact was checked, not who found it. The time the sensors need after
power-up was found by Julien Dorra. The questions this reference tries to answer are those of two references on another handheld, [Pan Docs](https://gbdev.io/pandocs/) and
[Game Boy: Complete Technical Reference](https://gekkio.fi/files/gb-docs/gbctr.pdf); nothing in here is taken from them.

**Sources.** [The notes on the other cameras](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/README.md), by [matu6968](https://github.com/matu6968/appotech-sdk), and their [licence](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/LICENSE); [where each fact of these pages was read in the original firmware](../../re/reference-sources.md).
