# The camera: parts and pins

Vision "Print Camera", model 211646, a children's camera with a thermal printer. Nobody of this project has opened one and read its parts: what is here was found by software, or seen from outside. **Another camera with the same chip has other pins.**

## Parts

| Part | What | Known |
|---|---|---|
| Chip | AppoTech / Buildwin JT5295, CPU at 144 MHz | [overview](../soc/overview.md) |
| RAM | 4 MiB, in the chip's package or beside it | [memory map](../soc/memory-map.md) |
| Flash | 2 MiB SPI: Zbit ZB25VQ16 (`5e4015`) or Puya P25Q16H (`856015`) | M · [flash.md](flash.md) |
| Power chip | on a serial bus of its own: supplies, clock with alarm, backlight | M F · [power.md](power.md) |
| Screen | NV3030B, 240 x 320 | M · [screen.md](screen.md) |
| Keys | seven, on one wire | M · [keys.md](keys.md) |
| Image sensors | two, ID `39`, 640 x 480 | M · [sensors.md](sensors.md) |
| Printer | 384 dots, stepper motor | M · [printer.md](printer.md) |
| Card slot | SD, one data line | M · [soc/sd.md](../soc/sd.md) |
| Loudspeaker, microphone | on the chip's own converters, no pins | M · [soc/audio.md](../soc/audio.md) |
| Lamp, status LED | white lamp; LED with blue and red | M · [power.md](power.md#lamp-and-status-led) |
| Battery | 3.7 V, 1300 mAh by its label | [power.md](power.md#battery) |

No infrared part, no radio, no accelerometer and no second chip with a program are known on it. The stock firmware calls the lamp's driver "ir".

## Pin table

| Pin | Direction | What | Active | Known |
|---|---|---|---|---|
| PA0, PA1, PA2 | the SD block's | card (PA1 input, PA2 output) | | M |
| PA3 | output | **printer motor** | | M |
| PA6 | input | print head temperature, ADC channel 1 | | M |
| PA7 | both | **paper sensor** (0 = paper; valid only with PB6 high); **blue of the status LED** (1 = lit); **UART** output of the BootROM and the stock firmware | | M |
| PA8, PA11 | the flash's | clock and data of the flash | | F |
| PA9 | output | **print head strobe: heats while high** | high | M |
| PA10 | output | flash chip select | low | F M |
| PB0 | output | lamp | high | M |
| PB1 | input | set by the key driver; what is on it is unknown | | F, ? |
| PB5 | output | print head latch, high at rest | low pulse | M |
| PB6 | output | **print head supply** | high | M |
| PC5–PC12 | the screen's | screen data | | M |
| PD0 | output | **printer motor** | | M |
| PD1 | output | power-down of the front sensor | high | M |
| PD2–PD9, PD11, PD12, PD14 | input | sensor data and sync | | M |
| PD10 | output | sensor clock, 24 MHz | | M |
| PD13 | output | I2C clock; **print head clock** | | M |
| PD15 | both | I2C data; **print head data** | | M |
| PE1 | the screen's | screen: write | low pulse | M · [screen](screen.md#reading-back) |
| PE2 | output | screen: command (0) or data (1) | | M |
| PE3 | input | screen's tearing line | | M |
| PE4 | the screen's | screen: chip select | low | M · same |
| PE10, PE11 | output | **printer motor** | | M |
| PE15 | ? | **unknown: leave alone** | | F, ? |
| all others | | no use known | | ? |

Not on pins of the banks: the reset of the screen (`0x886c` bit 10 with `0x8874` bit 8), the power-down of the selfie sensor (`0x8868` bit 12), the keys (ADC channel 3), the loudspeaker's amplifier (`0x8874` low byte), the power chip's bus (`0x88e0`).

**Two uses for one pin.** PD13 and PD15: print with the I2C off, and give the pins back after. PA7: the LED keeps the last reading of the paper sensor after a print, so it stays lit after "no paper" (M).

How to drive a pin: [soc/gpio.md](../soc/gpio.md). Sources: [AGENTS.md](../../../AGENTS.md), the driver of each part.

## What must not be done

These protect the camera; each has its reason.

| Rule | Why |
|---|---|
| Never raise PB6 while PA9 is high: drive **PA9 low first** | PA9 heats all the time it is high. The stock firmware leaves it high, so a program loaded into RAM finds it so |
| Keep pulses on PA9 short, with a limit that no fault can pass; no interrupts while PB6 is on | a dot heated for long burns |
| Never use the SD block's **four-line** mode | its lines are motor phases PA3, PE10, PE11 |
| Never run code or pin tables made for **another camera** "to see" | PD0 is a sensor reset there, a motor phase here |
| Leave **PE15** alone | nobody knows what it does; the stock firmware sometimes drives it low |
| Do not write the **flash** without the owner's word | a power cut half-way leaves a camera that starts only over USB; keep a dump first |
| Never put a file named **`DestBin.bin`** in the root of a card | the stock firmware erases the whole flash at power-on and writes the file in its place, unchecked |
| Do not change the RAM chip's or the power chip's registers without need | a supply set wrong could harm parts; which values are safe is not known |
| Do not unplug or interrupt a session with the **USB loader** | the ROM can stay in a state with a black screen: then the reset button |

## Connectors and openings

- **USB**: power, charging, and data.
- **SD card slot**.
- **Reset button**, in a small hole: press with a paperclip. It has brought back a camera with a black screen (M, once).
- No serial port outside: the UART's output is on the LED's pin, PA7.

## USB

What a computer sees (F M, [usb-entry.md](../../../re/usb-entry.md)):

| Vendor:product | When |
|---|---|
| `0219:3280` | stock firmware with a card it accepts: disk. Takes command `0xDA`, which goes to the loader |
| `1908:3282` | stock firmware without: webcam and microphone |
| `1908:3283` | webcam and disk: in the code, never seen |
| `1908:3319` | the ROM's loader ("BLDR"), and our programs' debug link |

The stock firmware decides once, when the cable is plugged in: a card that is not ready then gives the webcam. The controller: [soc/usb.md](../soc/usb.md).
