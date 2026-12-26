# The chip at a glance

The JT5295 is made by AppoTech, also seen as Buildwin, in a family named Ax3295B. It is a chip for cheap cameras: a small CPU, and hardware for everything a
CPU of that size could not do in time: scaling, JPEG, sending pictures to a screen.

## Specifications

| | | Known |
|---|---|---|
| CPU | OpenRISC, 32 bits, little endian, no delay slots, no floating point | M · [cpu.md](cpu.md) |
| Clock | 144 MHz; 96 MHz in the USB loader | M · [clocks-power.md](clocks-power.md) |
| Caches | 8 KiB for data, 8 KiB for code | M |
| RAM | 4 MiB, taken to be PSRAM: a separate chip or die at `0x02000000`, which a program has to start | M F · [ram.md](ram.md) |
| On-chip RAM | the low end from 0, as fast as the cache; tables of the JPEG peripherals and of the compositor | M F · [memory-map.md](memory-map.md) |
| BootROM | 26.5 KiB used, at `0x00100000`, starts from flash, card or USB | M F · [boot.md](boot.md) |
| Pins | five banks of 16 with pulls and interrupts | F · [gpio.md](gpio.md) |
| Interrupts | 32 lines, two vectors | M · [interrupts.md](interrupts.md) |
| Timers | four, with PWM outputs, one of them on the 32768 Hz oscillator; a free-running counter; a watchdog | M F · [timers.md](timers.md) |
| ADC | 10 bits, one converter for all channels | M · [adc.md](adc.md) |
| Serial | one UART, two I2C, one SPI for the flash, a second SPI | F M |
| Card | SD, 1 or 4 data lines | F M · [sd.md](sd.md) |
| USB | 2.0 high speed device, 6 endpoints each way | M O · [usb.md](usb.md) |
| Screen | 8-bit bus, compositor (display layers) with scaler and two overlays (OSD) | M F · [display.md](display.md) |
| Sensor input | camera interface (DVP): parallel, 8 bits, with a scaler | M · [capture.md](capture.md) |
| JPEG | one peripheral both ways, a second one that compresses the sensor's picture as it comes | M F · [jpeg.md](jpeg.md) |
| Sound | audio codec: loudspeaker output and microphone input, both with DMA | M · [audio.md](audio.md) |
| Real-time clock (RTC) | in a power management chip (PMIC) reached by a bus of its own | M · [../camera/power.md](../camera/power.md) |

Not found: a second CPU, floating point, a graphics processor, sprites or tiles, an infrared controller, Ethernet or radio.

## Block diagram

What moves data and where. All peripherals are set up through registers; those with an arrow to the RAM read or write it by themselves.

```
                 +--------+   instructions   +------------------+
                 |  CPU   |<-----------------| caches 2 x 8 KiB |<----+
                 |        |<---------------->|                  |<--+ |
                 +---+----+      data        +------------------+   | |
     l.mfspr/l.mtspr |  \---- on-chip RAM, BootROM (no cache)       | |
                     v                                              v v
   +---------------------------------------------------+      +------------+
   | registers of all peripherals (0x8000 ... 0xf8ff)  |      | RAM, 4 MiB |
   +---------------------------------------------------+      +-----+------+
                                                                    |
  image sensor --> sensor input --> scaler ---- NV21 picture ------>|
                        \--------> second JPEG peripheral -- file ->|
  screen <-- screen controller <-- compositor <-- NV21, overlays ---|
                                JPEG peripheral <-- both ways ----->|
  loudspeaker <-- codec <------------ samples ----------------------|
  microphone  --> codec ------------- samples --------------------->|
  flash <------- SPI <--------------- both ways ------------------->|
  card  <------- SD  <--------------- both ways ------------------->|
  DMA copy, rotation, run-length encoder 0xd000 <--- both ways ---->|
  USB <--> packet RAM 0x8000 (on chip) <--> CPU
```

The CPU does not see what a peripheral writes in the RAM while the data cache holds an older copy, nor does a peripheral see what the CPU left in the cache:
[cpu.md, "Caches and DMA"](cpu.md#caches-and-dma).

## What a program needs

A program is a piece of memory and an entry address. It is started by the BootROM from the flash or a card, or put in memory over USB: [programs.md](programs.md) has the forms and how
to build one. The least it must do, in this order:

1. Set the stack (r1), clear its variables. Interrupts are off, or on with the handlers of whoever ran before: clear bits 1 and 2 of register `CPU_SR` (`0x0018`).
2. **Turn both caches off and empty the instruction cache** ([cpu.md](cpu.md#caches)): without it a program started after another one runs old code. Turn them on again once the
   PSRAM runs.
3. **Feed the watchdog** or stop it (`0x5500` to `WDT_CON` (`0x880c`)): the BootROM leaves it running, with 1.8 s to go at most ([clocks-power.md](clocks-power.md#watchdog)).
4. On this camera, before anything else touches the pins: strobe PA9 low ([../camera/board.md](../camera/board.md#what-must-not-be-done)).
5. When it is the first to run after power-on: **switch on the supplies**, or the camera turns off when POWER is let go ([../camera/power.md](../camera/power.md#turning-on)).
6. When nothing before it has: set the CPU's clock ([clocks-power.md](clocks-power.md#pll1-the-cpus-clock)) and **start the PSRAM** ([ram.md](ram.md)). Until then it has the 20 KiB of
   on-chip RAM and must run from there.

Steps 1 to 4 as code, with the change of clock of step 6: [the start-up of the examples](programs.md#the-start-up-of-the-examples). Step 5: [the example of power.md](../camera/power.md#example-turning-on). The PSRAM of step 6: [the example of ram.md](ram.md#example).

Which of 5 and 6 apply depends on who started the program: [boot.md](boot.md#state-when-a-program-starts).
