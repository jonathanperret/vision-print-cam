# Hardware reference: the camera 211646 and its chip, the JT5295

For programmers who want to write code for this camera, or for another device with the same chip. It answers "which address, which bit, which pin,
in which order", and says for each answer how it is known.

**Being written** (2026-12-25): the pages below appear one by one on this branch.

## What is where

**The chip** ([soc/](soc/)): what is true of any JT5295.

| Page | Subject |
|---|---|
| `soc/overview.md` | Specifications, block diagram, what a program needs to start |
| `soc/cpu.md` | Registers, instructions, timing, caches, exceptions |
| `soc/interrupts.md` | The 32 lines, vectors, priorities, what the hardware saves |
| `soc/memory-map.md` | Every memory and what lies in it |
| `soc/boot.md` | BootROM, image header, order of the boot sources, state when a program starts |
| `soc/clocks-power.md` | Clocks, gates, supplies, reset, watchdog |
| `soc/gpio.md` | Pins and what is routed to them |
| `soc/timers.md`, `soc/adc.md`, `soc/uart.md`, `soc/i2c.md` | The small peripherals |
| `soc/spi-flash.md`, `soc/sd.md`, `soc/usb.md` | Flash, memory card, USB |
| `soc/display.md`, `soc/capture.md`, `soc/jpeg.md`, `soc/audio.md` | Screen, image sensor, JPEG, sound |
| `soc/copy.md` | Memory copies by hardware |
| `soc/registers.md` | **Every register**, in the order of its address |

**The camera** ([camera/](camera/)): what is true of the model 211646.

| Page | Subject |
|---|---|
| `camera/board.md` | Parts, pins, connectors, and what must not be done |
| `camera/screen.md`, `camera/keys.md`, `camera/sensors.md`, `camera/printer.md` | The parts one works with |
| `camera/power.md` | Battery, power chip, lamp, status LED |
| `camera/flash.md` | What the flash holds |

[open-questions.md](open-questions.md): what is not known, and the test that would settle it.
