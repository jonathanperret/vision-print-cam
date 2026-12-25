# The chip at a glance

The JT5295 is made by AppoTech, also seen as Buildwin; the stock firmware calls itself `Ax3295B-V3.0` ([AGENTS.md](../../../AGENTS.md)). It is a chip for cheap cameras: a small CPU, and hardware for everything a
CPU of that size could not do in time: scaling, JPEG, sending pictures to a screen.

## Specifications

| | | Known |
|---|---|---|
| CPU | OpenRISC, 32 bits, little endian, no delay slots, no floating point | M · [cpu.md](cpu.md) |
| Clock | 144 MHz as the stock firmware runs, 96 MHz in the USB loader | M · [cpu.md](../../../re/cpu.md) |
| Caches | 8 KiB for data, 8 KiB for code | M |
| RAM | 4 MiB, a separate chip or die at `0x02000000` | M |
| On-chip RAM | the low end from 0, as fast as the cache; tables of the JPEG blocks and of the compositor | M F · [memory-map.md](memory-map.md) |
| BootROM | 26.5 KiB used, at `0x00100000`, starts from flash, card or USB | M F · [boot.md](boot.md) |
| Pins | five banks of 16 with pulls and interrupts | F · [gpio.md](gpio.md) |
| Interrupts | 32 lines, two vectors | M · [interrupts.md](interrupts.md) |
| Timers | four, one of them on the 32768 Hz oscillator; a free counter; a watchdog | M F · [timers.md](timers.md) |
| ADC | 10 bits, one converter for all channels | M · [adc.md](adc.md) |
| Serial | one UART, two I2C, one SPI for the flash, a second SPI | F M |
| Card | SD, 1 or 4 data lines | F M · [sd.md](sd.md) |
| USB | 2.0 high speed device, 6 endpoints each way | M O · [usb.md](usb.md) |
| Screen | 8-bit bus, compositor with scaler and two overlays | M F · [display.md](display.md) |
| Sensor input | parallel, 8 bits, with a scaler | M · [capture.md](capture.md) |
| JPEG | one block both ways, a second one that compresses the sensor's picture as it comes | M F · [jpeg.md](jpeg.md) |
| Sound | loudspeaker output and microphone input, both with DMA | M · [audio.md](audio.md) |
| Real-time clock | in a power chip reached by a bus of its own | M · [../camera/power.md](../camera/power.md) |

Not found: a second CPU, floating point, a graphics processor, sprites or tiles, an infrared controller, Ethernet or radio. The stock firmware's device `ir` only switches a pin (the lamp).

## Block diagram

What moves data and where. All blocks are set up through registers; those with an arrow to the RAM read or write it by themselves.

```
                 +--------+   instructions   +------------------+
                 |  CPU   |<-----------------| caches 2 x 8 KiB |<----+
                 |        |<---------------->|                  |<--+ |
                 +---+----+      data        +------------------+   | |
     l.mfspr/l.mtspr |  \---- on-chip RAM, BootROM (no cache)       | |
                     v                                              v v
   +---------------------------------------------------+      +------------+
   | registers of every block (SPR 0x8000 ... 0xf8ff)  |      | RAM, 4 MiB |
   +---------------------------------------------------+      +-----+------+
                                                                    |
  image sensor --> sensor input --> scaler ---- NV21 picture ------>|
                        \--------> second JPEG block -- file ------>|
  screen <-- screen controller <-- compositor <-- NV21, overlays ---|
                                     JPEG block <-- both ways ----->|
  loudspeaker <-- codec <------------ samples ----------------------|
  microphone  --> codec ------------- samples --------------------->|
  flash <------- SPI <--------------- both ways ------------------->|
  card  <------- SD  <--------------- both ways ------------------->|
  copy channels, rotation engine, block 0xd000  <--- both ways ---->|
  USB <--> packet RAM 0x8000 (on chip) <--> CPU
```

The CPU does not see what a block writes in the RAM while the data cache holds an older copy, nor does a block see what the CPU left in the cache:
[cpu.md, "Caches and DMA"](cpu.md#caches-and-dma).

## What a program needs

A program is a piece of memory and an entry address. It is started by the BootROM from the flash or a card, or put in RAM over USB ([boot.md](boot.md)). The least it must do, in
this order:

1. Set the stack (r1), clear its variables. Interrupts are off, or on with the handlers of whoever ran before: clear bits 1 and 2 of register `0x0018`.
2. **Turn both caches off and empty the instruction cache** ([cpu.md](cpu.md#caches)): without it a program started after another one runs old code. Then turn them on.
3. **Feed the watchdog** or stop it (`5500` to `0x880c`): the loader and the stock firmware leave it running ([clocks-power.md](clocks-power.md#watchdog)).
4. After a start from the flash: switch on the supplies, or the camera turns off when POWER is let go ([../camera/power.md](../camera/power.md)).
5. On this camera, before anything else touches the pins: strobe PA9 low ([../camera/board.md](../camera/board.md#what-must-not-be-done)).
6. After a start over USB: raise the clock from 96 to 144 MHz if it wants to ([clocks-power.md](clocks-power.md#pll1-the-cpus-clock)).

[rust-sdk/jt5295](../../../rust-sdk/jt5295) does all of it; [rust-sdk/example](../../../rust-sdk/example) is the program to copy.
