# Hardware reference: the camera 211646 and its chip, the JT5295

For programmers who want to write code for this camera, or for another device with the same chip. It answers "which address, which bit, which pin, in which
order", and says for each answer how it is known.

The camera is a small handheld: one chip with a CPU at 144 MHz, 4 MiB of RAM and 2 MiB of flash, a 320 x 240 screen, seven keys, two image sensors, a
thermal printer, a memory card, USB, a loudspeaker and a microphone. The maker of the chip publishes nothing that we know of. Everything here was measured on a camera or
read in its firmware by the people of this project and of the ones it is built on.

**In a hurry?** [What a program needs to start](soc/overview.md#what-a-program-needs) and [what must not be done](camera/board.md#what-must-not-be-done).

## What is where

**The chip**: what is true of any JT5295.

| Page | Subject |
|---|---|
| [overview](soc/overview.md) | Specifications, block diagram, what a program needs |
| [cpu](soc/cpu.md) | Registers, instructions and their timing, caches, exceptions, waiting |
| [interrupts](soc/interrupts.md) | The lines, the two vectors, priorities, what a handler must save |
| [memory-map](soc/memory-map.md) | Every memory and what lies in it; how registers are reached |
| [boot](soc/boot.md) | BootROM, order of the sources, image header, state when a program starts, routines that can be called |
| [bootrom](soc/bootrom.md) | The whole BootROM as pseudocode: its variables, routines and tables |
| [clocks-power](soc/clocks-power.md) | Clocks, gates, resets, analog supplies, watchdog, using less power |
| [gpio](soc/gpio.md) | Pins, what is routed to them, pin interrupts |
| [timers](soc/timers.md), [adc](soc/adc.md), [uart](soc/uart.md), [i2c](soc/i2c.md) | The small peripherals |
| [spi-flash](soc/spi-flash.md), [sd](soc/sd.md), [usb](soc/usb.md) | Flash, memory card, USB |
| [display](soc/display.md), [capture](soc/capture.md), [jpeg](soc/jpeg.md), [audio](soc/audio.md) | Screen, sensor input, JPEG, sound |
| [copy](soc/copy.md) | Blocks that move data: copies, rotation, second SPI, parallel output, the block at `0xd000` |
| [registers](soc/registers.md) | **Every register**, in the order of its number |

**The camera**: what is true of the model 211646. Another device with this chip has other pins and other parts.

| Page | Subject |
|---|---|
| [board](camera/board.md) | Parts, **pin table**, connectors, what must not be done |
| [screen](camera/screen.md), [keys](camera/keys.md), [sensors](camera/sensors.md), [printer](camera/printer.md) | The parts one works with |
| [power](camera/power.md) | Power chip and its clock, battery, turning on and off, lamp, status LED |
| [flash](camera/flash.md) | What the flash holds |

[open-questions](open-questions.md): what is not known, and the test that would settle it.
[check_bootrom.py](soc/check_bootrom.py): says which of the BootROM's routines and registers are missing from its page.
[check_registers.py](check_registers.py): finds the registers used by the code and says which are missing here.

## How things are written

- `0x8840` in the chip's pages is the number of a **special register** (SPR), not a memory address, wherever the text says register. Memory addresses have eight digits
  (`0x02000000`) or are named as such.
- `0x0202a8dc` and other addresses from `0x02000000` to `0x0207c3ff` given as a source are places in the **stock firmware's code**, at its address in RAM; the place in the flash is
  that less `0x01ffde00`. From `0x100000` to `0x1069ff`: the BootROM. `re/prepare.py` makes the disassembly they are in.
- Bits are numbered from 0, the lowest; `14:10` is the field from bit 14 down to bit 10. "Word" is 32 bits; everything is little endian.
- PA7 is pin 7 of bank A. "High" and 1 are the same.
- Memory maps have the highest address on top.
- *Stock firmware*: what the camera was sold with. *Bootstrap*: its first 8 KiB, which start the RAM chip. *Loader*: the BootROM's USB mode. *Our programs*, *our drivers*: those of
  this repository, in [rust-sdk/](../../rust-sdk).

## How far to trust it

Each table or statement that matters has one or more of these letters, and a link to where it comes from.

| Letter | Means |
|---|---|
| **M** | **Measured** on this camera, or seen there: a program of ours that relies on it works |
| **F** | **Read in the firmware** of this camera or in its BootROM: what the code does. The meaning given to it is ours |
| **O** | From the [notes on two **other cameras**](../../re/soc/README.md) with this chip, and not checked on this one |
| **I** | **Inferred**: it fits what is known, nobody has tried it |
| **G** | From a public manual (OpenRISC, MUSB, SD cards, the screen's controller): general knowledge, not checked here |
| **?** | **Unknown**, or the important part of it is |

When a program of ours runs in the emulator only, that is said. **The emulator is not evidence**: some of what it does is invented
([its README](../../emu/README.md) says what).

This reference has one home for each fact; the notes in [re/](../../re) tell how it was found. If the two disagree, look at the date, then at the firmware, and correct the wrong
one.

## Credits

The notes on the chip in [re/soc/](../../re/soc/README.md) are by matu6968, from their C SDK (MIT licence, [LICENSE](../../re/soc/LICENSE)); most of what is marked O comes from there. The time the sensors need after
power-up was found by Julien Dorra. The questions this reference tries to answer are those of two references on another handheld, [Pan Docs](https://gbdev.io/pandocs/) and
[Game Boy: Complete Technical Reference](https://gekkio.fi/files/gb-docs/gbctr.pdf); nothing in here is taken from them.
