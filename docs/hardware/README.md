# Hardware reference: the camera 211646 and its chip, the JT5295

For programmers who want to write code for this camera, or for another device with the same chip. It answers "which address, which bit, which pin, in which
order", and says for each answer how it is known.

The camera is a small handheld: one chip with a CPU at 144 MHz, 4 MiB of RAM and 2 MiB of flash, a 320 x 240 screen, seven keys, two image sensors, a
thermal printer, a memory card, USB, a loudspeaker and a microphone. The maker of the chip publishes nothing that we know of. Everything here was measured on a camera or
read in its firmware by the people of this project and of the ones it is built on.

**It stands on its own.** A page says what the hardware is and what to write to it, in which order, with the values: no program, library or firmware has to be read, called or
kept in the flash to use it. The one thing taken as given is the BootROM, which is part of the chip.

**In a hurry?** [What a program needs to start](soc/overview.md#what-a-program-needs), [how to build and load one](soc/programs.md) and [what must not be done](camera/board.md#what-must-not-be-done).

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
| [registers](soc/registers.md) | **Every register**, in the order of its number |

**The camera**: what is true of the model 211646. Another device with this chip has other pins and other parts.

| Page | Subject |
|---|---|
| [board](camera/board.md) | Parts, **pin table**, connectors, what must not be done |
| [screen](camera/screen.md), [keys](camera/keys.md), [sensors](camera/sensors.md), [printer](camera/printer.md) | The parts one works with |
| [power](camera/power.md) | PMIC and its clock, battery, turning on and off, lamp (torch), status LED |
| [flash](camera/flash.md) | The flash chip, and what a flash must hold for the camera to start |

[open-questions](open-questions.md): what is not known, and the test that would settle it.
For those who keep these pages: [check_bootrom.py](soc/check_bootrom.py) says which of the BootROM's routines and registers are missing from its page, and
[check_registers.py](check_registers.py) which registers that code is seen to use are missing from the table.

## How things are written

- `0x8840` in the chip's pages is the number of a **special register** (SPR), not a memory address, wherever the text says register. Memory addresses have eight digits
  (`0x02000000`) or are named as such.
- Addresses from `0x100000` to `0x1069ff` are places in the **BootROM**, the same in every chip.
- **A number in code font without `0x` is hexadecimal** when it is a value written to or read from a register, a mask, a command, an address added to another or a byte of data: `10` is sixteen, `c` twelve. With
  `0x` it is a register's number or an address. Numbers in plain text are decimal: bit numbers, counts, sizes, times, frequencies, and decimal values where a unit or the text says so ("= 71", "wait 40 ms").
- **"R = X" writes the whole register.** "Set X in R", "set bit n" and "OR X into R" read the register, OR, and write it back, keeping the other bits; "clear" likewise with AND NOT; "bits a:b of R = X" changes
  that field alone.
- Bits are numbered from 0, the lowest; `14:10` is the field from bit 14 down to bit 10. "Word" is 32 bits; everything is little endian.
- PA7 is pin 7 of bank A. "High" and 1 are the same.
- Memory maps have the highest address on top.
- *Loader*: the BootROM's USB mode. *Original firmware*: what the camera was sold with; it is named here only where a camera that still has it behaves in a way a programmer must know.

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
| GPIO, port | pins, bank | [gpio](soc/gpio.md) |
| Interrupt request, IRQ | line | [interrupts](soc/interrupts.md) |
| JPEG codec, encoder, decoder | JPEG peripheral, second JPEG peripheral | [jpeg](soc/jpeg.md) |
| LCD controller, MCU or 8080 interface | screen controller | [display](soc/display.md) |
| LDO, regulator | supply output 0 to 3 (the chip's; probably), supplies (the PMIC's) | [clocks-power](soc/clocks-power.md#analog-supplies-of-the-chip), [power](camera/power.md) |
| PMIC, power management chip | PMIC | [power](camera/power.md) |
| Prescaler | divider | [timers](soc/timers.md#control) |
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
| **O** | Measured on two **other cameras** with this chip, and not checked on this one |
| **I** | **Inferred**: it fits what is known, nobody has tried it |
| **G** | From a public manual (OpenRISC, MUSB, SD cards, the screen's controller): general knowledge, not checked here |
| **?** | **Unknown**, or the important part of it is |

What ran in an emulator only counts as not tried: an emulator does what its author believed.

This reference has one home for each fact, and holds only what is known now. How each was found, with dates, attempts and the places in the original firmware's code, is in the
research notes, which nobody needs to read to write a program; a page names its notes in its last line.

## Credits

Most of what is marked O comes from matu6968's notes on the chip, from their C SDK (MIT licence). The time the sensors need after
power-up was found by Julien Dorra. The questions this reference tries to answer are those of two references on another handheld, [Pan Docs](https://gbdev.io/pandocs/) and
[Game Boy: Complete Technical Reference](https://gekkio.fi/files/gb-docs/gbctr.pdf); nothing in here is taken from them.

**Sources.** [The notes on the other cameras](../../re/soc/README.md) and their [licence](../../re/soc/LICENSE); [where each fact of these pages was read in the original firmware](../../re/reference-sources.md).
