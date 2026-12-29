# The camera: parts and pins

Vision "Print Camera", model 211646, a children's camera with a thermal printer. Nobody of this project has opened one and read its parts: what is here was found by software, or seen from outside. **Another camera with the same chip has other pins.**

## Parts

| Part | What | Known |
|---|---|---|
| Chip | AppoTech / Buildwin JT5295, CPU at 144 MHz | [overview](../soc/overview.md) |
| RAM | 4 MiB of PSRAM, in the chip's package or beside it | [ram](../soc/ram.md) |
| Flash | 2 MiB SPI: Zbit ZB25VQ16 (`5e4015`) or Puya P25Q16H (`0x856015`) | M · [flash.md](flash.md) |
| Power management chip (PMIC) | on a serial bus of its own: supplies, clock with alarm, backlight | M F · [power.md](power.md) |
| Screen | NV3030B, 240 x 320 | M · [screen.md](screen.md) |
| Keys | seven, on one wire | M · [keys.md](keys.md) |
| Image sensors | two, ID `0x39`, 640 x 480 | M · [sensors.md](sensors.md) |
| Printer | 384 dots, stepper motor | M · [printer.md](printer.md) |
| Card slot | SD, one data line | M · [soc/sd.md](../soc/sd.md) |
| Loudspeaker, microphone | on the chip's own audio codec, no pins | M · [soc/audio.md](../soc/audio.md) |
| Lamp, status LED | white lamp (torch); LED with blue and red | M · [power.md](power.md#lamp-and-status-led) |
| Battery | 3.7 V, 1300 mAh by its label | [power.md](power.md#battery) |

No infrared part, no radio, no accelerometer and no second chip with a program are known on it.

## Pin table

| Pin | Direction | What | Active | Known |
|---|---|---|---|---|
| PA0, PA1, PA2 | the SD peripheral's | card, on one data line. The peripheral drives them once routed; only the direction bits of PA1 (input) and PA2 (output) are written, PA0's is left as it is, and all three get a pull-up (F, M). **Which of the three is the clock, the command and the data is not known**: the peripheral decides, and nothing read or measured tells them apart. By the directions PA2 is probably the clock and PA1 the data (I) | | M, ? |
| PA3 | output | **printer motor** | | M |
| PA6 | input | print head temperature, ADC channel 1 | | M |
| PA7 | both | **paper sensor** (0 = paper; valid only with PB6 high); **blue of the status LED** (1 = lit); **UART** output, as the BootROM routes it | | M |
| PA8, PA11 | the flash's | clock and data of the flash | | F |
| PA9 | output | **print head strobe: heats while high** | high | M |
| PA10 | output | flash chip select | low | F M |
| PB0 | output | lamp | high | M |
| PB1 | input | made an input, without pulls, where the keys are set up in the cameras as sold; what is on it is unknown | | F, ? |
| PB5 | output | print head latch, high at rest | low pulse | M |
| PB6 | output | **print head supply** | high | M |
| PC5–PC12 | the screen's | screen data | | M |
| PD0 | output | **printer motor** | | M |
| PD1 | output | power-down of the front sensor | high | M |
| PD2–PD9, PD11, PD12, PD14 | input | sensor data and sync | | M |
| PD10 | output | sensor clock, 24 MHz | | M |
| PD13 | output | I2C clock; **print head clock** | | M |
| PD15 | both | I2C data (its direction bit set to input for the I2C; the peripheral drives it all the same: [soc/i2c.md](../soc/i2c.md)); **print head data** (an output then) | | M |
| PE1 | the screen's | screen: write | low pulse | M · [screen](screen.md#reading-back) |
| PE2 | output | screen: command (0) or data (1) | | M |
| PE3 | input | screen's tearing-effect (TE) line | | M |
| PE4 | the screen's | screen: chip select | low | M · same |
| PE10, PE11 | output | **printer motor** | | M |
| PE15 | ? | **unknown: leave alone** | | F, ? |
| all others | | no use known; PA13 to PA15 and PB7 to PB15 are not there ([gpio](../soc/gpio.md#registers-of-a-bank)) | | ? |

Not on pins of the banks: the reset of the screen (`PWR_CON1` (`0x886c`) bit 10 with `PWR_CON3` (`0x8874`) bit 8), the power-down of the selfie sensor (`PWR_CON0` (`0x8868`) bit 12), the keys (ADC channel 3), the loudspeaker's amplifier (`PWR_CON3` low byte), the PMIC's bus (`PMIC_CON`, `0x88e0`).

**Two uses for one pin.** PD13 and PD15: print with the I2C off, and give the pins back after. PA7: the LED keeps the last reading of the paper sensor after a print, so it stays lit after "no paper" (M).

How to drive a pin: [soc/gpio.md](../soc/gpio.md).

## What must not be done

These protect the camera; each has its reason.

| Rule | Why |
|---|---|
| Never raise PB6 while PA9 is high: drive **PA9 low first** | PA9 heats all the time it is high. **A camera's original firmware leaves it high**, so a program loaded over USB after it finds it so (M) |
| Keep pulses on PA9 short, with a limit that no fault can pass; no interrupts while PB6 is on | a dot heated for long burns |
| Never use the SD peripheral's **four-line** mode | its lines are motor phases PA3, PE10, PE11 |
| Never run code or pin tables made for **another camera** "to see" | PD0 is a sensor reset there, a motor phase here |
| Leave **PE15** alone | nobody knows what it does; the original firmware sometimes drives it low (F) |
| Do not write the **flash** without the owner's word | a power cut half-way leaves a camera that starts only over USB; keep a dump first |
| Never put a file named **`DestBin.bin`** in the root of a card of a camera that still has its original firmware | that firmware erases the whole flash at power-on and writes the file in its place, unchecked (F) |
| Do not write the PSRAM's or the PMIC's registers but as [ram.md](../soc/ram.md) and [power.md](power.md) have them | a supply set wrong could harm parts; which values are safe is not known |
| Do not unplug or interrupt a session with the **USB loader** | the ROM can stay in a state with a black screen: then the reset button |

## Connectors and openings

- **USB**: power, charging, and data.
- **SD card slot**.
- **Reset button**, in a small hole: press with a paperclip. It has brought back a camera with a black screen (M, once).
- No serial port outside: the UART's output is on the LED's pin, PA7.

## USB

The controller: [soc/usb.md](../soc/usb.md). What a computer sees is the program's choice, but for the ROM's loader. A camera that still has its original firmware shows (F M):

| Vendor:product | When |
|---|---|
| `1908:3319` | the ROM's loader ("BLDR v1.00"): [how to load a program through it](../soc/programs.md#1-over-usb-by-the-bootroms-loader) |
| `0219:3280` | original firmware, with a card it accepts: a disk. It takes a command `da` that sends it to the loader. A 2 GB FAT32 card was accepted, a 64 GB exFAT one was not |
| `1908:3282` | original firmware, without such a card: webcam and microphone only, and no way to the loader |
| `1908:3283` | webcam and disk: in its code, never seen |

That firmware decides once, when the cable is plugged in: a card that is not ready then gives the webcam.

**Sources.** [The ways into the original firmware over USB](../../../re/usb-entry.md); [its updater](../../../re/stock-updater.md); [the pins of the card](../../../re/sd-pins.md), [of the screen](../../../re/screen-pins.md).
