# Open questions

What this reference cannot answer, and the test that would settle it. *Camera*: a program in RAM, unless said otherwise. *Firmware*: reading the disassembly is enough. The first table of each part holds what a programmer would miss most.

## CPU, memory, start

| Question | What we know | Test |
|---|---|---|
| Is there an instruction, or a register, that stops the CPU until an interrupt? | none is known, the manual's register for it was not tried ([cpu](soc/cpu.md#waiting-and-using-less-power)); the stock firmware waits in loops | Camera: write each bit of SPR `0x4000`, with timer 0 waking the CPU, and time it; measure the current with a USB meter |
| What are the registers at power-on, before any program? | only what the ROM leaves, by its code | Camera: a program in the flash that copies them before it writes any; needs the owner's word for the flash. Partly: from the ROM's hidden KiB as in [romprobe](../../re/bootrom-hidden.md) |
| How big is the on-chip RAM, and does it repeat? | parts in use only ([memory-map](soc/memory-map.md)) | Camera: write marks upwards from the last known address, on a program that uses none of it |
| How long do an interrupt's entry and exit take while the capture, sound or the card use the RAM, or through vector `0x80`? | idle and with the screen: [interrupts](soc/interrupts.md) | Camera: timer 1 interrupt that reads its own count, with each block running |
| What do the RAM chip's bandwidth and its order of access (`0x92a4`…) allow? | each user has a priority | Camera: a copy loop timed with each block on, then with the fields changed |
| Are the factory words the same on two cameras? | how the ROM reads them; one camera has `00000000`, `00000043`, `ce000000` ([clocks-power](soc/clocks-power.md)) | Another camera: read `0x4fa4` (XOR `5e0651f1`), `0x4fa8`, `0x4fac` before anything overwrites them |
| Does the BootROM start from the card if the flash holds no valid header? | by its code, yes, third in order; with a valid flash it does not | Camera with a flash that can be lost, or one whose flash select is held off |
| Does a program stored scrambled start (header flags 7 and 1), from the flash and from a card? | [boot](soc/boot.md#the-header) | From the flash the code does it, tried in the emulator only. From a card it cannot: the key does not change a card's data ([cardkey.py](../../re/bootrom-hidden/cardkey.py), camera). Camera with a flash that can be lost: a scrambled image |

## Clocks, power

| Question | What we know | Test |
|---|---|---|
| What does the camera draw, in any state? | nothing | A USB power meter, or an ammeter at the battery: idle, 96 MHz, backlight off, sensors off, printing |
| What are the gates, resets and dividers without a name? | [clocks-power](soc/clocks-power.md) | Camera: close one gate at a time and look at which block stops |
| How long are the watchdog's settings on this camera? | from other cameras | Camera: start it, read the clock of the power chip before and after the reset |
| What voltages do the levels of the selectors and of the power chip give? | the stock firmware's values | An open camera and a voltmeter |
| Is the alarm still marked pending after it turned the camera on? | the stock firmware clears it at once | Camera: `waketimer` with `cold::alarm_at_start()` shown |
| How good is the clock, how long does it last without battery? | it goes on through power-offs | Set it, compare after a week |
| Does the battery's level read right? | read in the firmware, emulator only | Camera: compare with a voltmeter, or with the stock firmware's symbol, over a discharge |
| What lights the red LED? | seen off with USB in: not simply the USB supply | Watch it through a whole charge, from empty to full |

## Pins and small peripherals

| Question | What we know | Test |
|---|---|---|
| What is **PE15**? | an input at times, driven low at others | An open camera: follow the track. Not by software |
| What is on PB1? | set as an input by the key driver | Camera: read it with keys, card, cable and paper in all states |
| Which selector is what, for those without a name (0, 1, 4, 6, 12, 13)? | fields and widths | Firmware of other devices with this chip |
| What do the registers `0x8140`, `0x8180` of a bank set: strength, speed? | written at some pins | An oscilloscope on PB0's lamp |
| Which pins can raise a pin interrupt, and on which edge? | registers `0x83c4`, `0x83c8` ([gpio](soc/gpio.md#pin-interrupts)) | Camera: PA7 with paper moved in and out, once each bit is set |
| Do the timers' pulse outputs work, on which pins? | read in the firmware | Camera: a pulse output on PB0 (lamp) if it is one of them |
| What are the other ADC channels? | 1, 3, 9, 11 are known | Camera: read all 16 with and without the cable |
| Does the UART receive on this camera, on any free pin? | the stock firmware routes no input | An open camera |

## Screen and pictures

| Question | What we know | Test |
|---|---|---|
| How opaque is an **overlay's** colour by byte 2 of its palette word, what are the options of `0xc85c`, where is the second palette, does the compositor unpack runs? | one byte a pixel, palette, packed runs: [display](soc/display.md#0xc818-parts-on) | Camera: page 4 of [compositor](../../rust-sdk/compositor/README.md), to be looked at |
| Is a scaled picture right, and how does its filter look? | enlarging to 3 times and making smaller to 1/2 end, 1/3 does not: [display](soc/display.md#the-scaler) | Camera: page 3 of [compositor](../../rust-sdk/compositor/README.md), to be looked at |
| Does the compositor take other formats than NV21? | the stock driver has no field for one; overlays have 8 bits and a palette | Camera: page 5 of [compositor](../../rust-sdk/compositor/README.md), to be looked at |
| Which line is the panel refreshing? | only the start is known | none: there is no way to read it. The time since the event stands for it |
| What do the orders of `0xc818` 10:8 show, and which sizes go with 4 to 6? | where each starts: [display](soc/display.md#0xc818-parts-on) | Camera: pages 1, 2, 7 to 9 and 12 of [compositor](../../rust-sdk/compositor/README.md), to be looked at |
| How far can the screen's bus clock go? | divider 11 of the stock firmware | Camera: smaller values of `0x887c`, look at the picture |
| Has the backlight steps? | on and off | Camera: PWM by the program on the power chip's bit, look for flicker |

## Capture, JPEG, sound, card, USB

| Question | What we know | Test |
|---|---|---|
| Do the sensor's exposure, gain and white balance registers work here as on the other camera? | same ID, same table | Camera: `Camera::set_longest_exposure`, `set_fixed_exposure`, and look |
| What do the error events of `0xb00c` mean each? | a mask | Firmware: none more to find; camera: wrong clock, wrong size, one at a time |
| Can the second JPEG block be used from our programs? | the stock firmware's registers | Camera: its start sequence, output looked at on the computer |
| Which files does the JPEG decoder take: 4:4:4, greyscale, 4096 wide? | 4:2:0 and 4:2:2, up to 2048 x 1536, are what our decoder gives it | Camera: a set of files, compared with a software decoder |
| What do the converter's registers 10 to 14 do? | values | Camera: play a tone, record it with a microphone, change one |
| Can sound be played and recorded at once? | separate DMAs | Camera |
| What are the smallest blocks and alignments of each DMA? | what we use | Camera: smaller ones until it fails, for each |
| How fast is the card on this camera, and does the change to high speed always work? | measured on others | Camera: read and write 10 MB on several cards |
| Do USB endpoints 5 and 6 work? What is the second controller? | [usb](soc/usb.md) | Camera: a test descriptor; firmware of the ROM at `0x105c68` |
| Does the flash key change what is **written**? | it changes what is read | Not on a camera's flash by accident: a changed command could erase. With a flash that can be lost only |
| What are the block at `0x8980`, the second SPI, the parallel output for? | registers | Firmware of other devices with this chip |

## Printer

| Question | What we know | Test |
|---|---|---|
| What temperature is a value of the thermistor? | bands and pulses | An open camera: a thermometer on the head |
| How dark is a pass, does the darkness follow the passes in a straight line? | nothing measured | Print steps of grey, scan them |
| How much does the battery's voltage drop, and does the darkness suffer? | the stock firmware makes pulses longer when it is low | Camera: read channel 9 before and after lines of all black |
| Can paper be moved back? | the stock firmware never does | Camera: the phases in reverse order, with the paper held loosely |
| Dots to the millimetre, width, type of the head? | 384 dots | Measure a print with a ruler |

## Settled lately

- The BootROM's hidden first KiB, and the order of its sources: [bootrom-hidden.md](../../re/bootrom-hidden.md).
- What the flash key does: the same.
- The clock goes on while the camera is off: read on the camera on 2026-12-24.
