# Open questions

What this reference cannot answer, and the test that would settle it. *Camera*: a program loaded over USB, unless said otherwise. *Code*: reading the code of the BootROM or of the cameras' original firmware is enough. The first table of each part holds what a programmer would miss most.

## CPU, memory, start

| Question | What is known | Test |
|---|---|---|
| Is there an instruction, or a register, that stops the CPU until an interrupt? | none is known, the manual's register for it was not tried ([cpu](soc/cpu.md#waiting-and-using-less-power)) | Camera: write each bit of SPR `0x4000`, with timer 0 waking the CPU, and time it; measure the current with a USB meter |
| Do the vectors move with a base other than 0 in register `CPU_VBASE` (`0x0050`)? | only base 0 was seen, with bit 14 of `CPU_SR` (`0x0018`) set; the register is the OpenRISC manual's for that ([interrupts](soc/interrupts.md#taking-an-interrupt-step-by-step)) | Camera: a stub in the PSRAM at a base + `0x50`, written back from the cache, the base in `CPU_VBASE`, timer 1's interrupt on; a second stub at on-chip `0x50` tells where the CPU went |
| What are the registers at power-on, before any program? | only what the ROM leaves, by its code | Camera: a program in the flash that copies them before it writes any; needs the owner's word for the flash. Partly: by entering the ROM's start-up from a program and stopping it with a timer |
| How long do an interrupt's entry and exit take while the capture, sound or the card use the RAM, or through vector `0x80`? | idle and with the screen: [interrupts](soc/interrupts.md) | Camera: timer 1 interrupt that reads its own count, with each peripheral running |
| What do the PSRAM's bandwidth and its order of access (`0x92a4`…) allow? | each user has a priority | Camera: a copy loop timed with each peripheral on, then with the fields changed |
| Are the factory words (probably eFuse) the same on two cameras? | how the ROM reads them; one camera has `0x00000000`, `0x00000043`, `ce000000` ([clocks-power](soc/clocks-power.md)) | Another camera: read `0x4fa4` (XOR `5e0651f1`), `0x4fa8`, `0x4fac` before anything overwrites them |
| Does the BootROM start from the card if the flash holds no valid header? | by its code, yes, third in order; with a valid flash it does not | Camera with a flash that can be lost, or one whose flash select is held off |
| Does a program stored scrambled start (header flags 7 and 1), from the flash and from a card? | from the flash the ROM's code does it ([boot](soc/boot.md#the-header)); from a card it cannot, since the key does not change a card's data (M) | Camera with a flash that can be lost: a scrambled image |
| How is the CRC-16 of a loaded program computed (`SPI0_260`, `0x9260`)? | the ROM compares it only if the header asks | Camera: read `SPI0_260` after reads of known data with bit 4 of `SPI0_CON` (`0x9000`) set, and fit a polynomial |
| Does the start of the PSRAM work written anew, and what do its values mean? | the writes of the cameras as sold, in their order ([ram](soc/ram.md)) | Camera with a flash that can be lost; or over USB from a loader reached with the PSRAM never started |
| How fast is the CPU before a PLL is chosen? | the ROM runs so until a program sets PLL1 | Camera: count a loop against timer 0 in code entered straight from the ROM |
| Can the factory words still be read through `FACT_DATA` (`0x9940`) once the ROM has set bit 9 of `FACT_CON` (`0x9944`)? | the ROM's copies stay in on-chip RAM | Camera: do the ROM's reading again and compare |
| After a read of register 1 or 3, which address is in `CPU_EPC` (`0x0040`)? Which other numbers without a register give vector `0x20`, since `0x0300` and `0x1c00` do not? Does the hardware give registers back at `l.rfe` for vectors `0x20`–`0x70`, as for `0x80`? | the exception comes at the next instruction; `0x70` leaves the instruction's own address ([cpu](soc/cpu.md#exceptions)) | Camera: a handler that stores `CPU_EPC` and changes every register |
| Does the PSRAM keep its contents through a reset of the main chip? | lost at power-off | Camera: a pattern, a watchdog reset, a start that does not test the RAM |
| Why must the seven instructions that change the CPU's clock lie in one block of 32 bytes, when a line of the cache is 16 bytes? Is the instruction cache needed at all for it? | a change written so works; the PSRAM does not answer meanwhile ([clocks-power](soc/clocks-power.md#pll1-the-cpus-clock), [cpu](soc/cpu.md#caches)) | Camera: the same routine at each of the eight places in a block of 32 bytes, and with the instruction cache off, a hundred starts each |

## Clocks, power

| Question | What is known | Test |
|---|---|---|
| What does the camera draw, in any state? | nothing | A USB power meter, or an ammeter at the battery: idle, 96 MHz, backlight off, sensors off, printing |
| What are the clock gates, resets and dividers without a name? | [clocks-power](soc/clocks-power.md) | Camera: close one clock gate at a time and look at which peripheral stops |
| Are the bits of `CLK_GAT0` (`0x8840`) and `CLK_GAT1` (`0x8844`) clock gates, or plain enable bits? | taken to be clock gates, by how the code uses them and where they stand ([clocks-power](soc/clocks-power.md#clock-gates)); nothing measured | Camera, three tests. Set timer 1's bit while it counts, wait by timer 0, clear it: a timer whose clock was stopped has held its count and goes on from there. Write a register of the peripheral with the bit set, and read it back, then and after clearing the bit. Measure the current with the bits set and cleared |
| How long are the watchdog's settings on this camera? | from other cameras | Camera: start it, read the clock of the PMIC before and after the reset |
| Which of the ten steps of [turning on](camera/power.md#turning-on) does a program need that uses no sensor, no microphone and no screen? | steps 1 to 3, by what they do; 9 and 10 are for the sensors and the microphone, by what they supply; the ten were only done together | Camera with a flash that can be lost: a program in the flash that leaves out one step at a time, and stays on or does not |
| What voltages do the levels of the supply outputs and of the PMIC give? What are PMIC registers `0x42`, `0x44`, `5a` and bit 0 of `0x54`? | the values that work | An open camera and a voltmeter |
| Is the alarm still marked pending after it turned the camera on? | it turns the camera on; the bit is seen with the camera on | Camera: a program in the flash that shows bit 1 of `PMIC_CON` (`0x88e0`) as it finds it |
| How good is the clock, how long does it last without battery? | it goes on through power-offs | Set it, compare after a week |
| Does the battery's level read right? By how much should a low battery lengthen the printer's pulses? | the arithmetic, read in code; not run on a camera | Camera: compare with a voltmeter over a discharge |
| What lights the red LED? | seen off with USB in: not simply the USB supply | Watch it through a whole charge, from empty to full |

## Pins and small peripherals

| Question | What is known | Test |
|---|---|---|
| What is **PE15**? | an input at times, driven low at others | An open camera: follow the track. Not by software |
| What is on PB1? | made an input where the keys are set up, in the cameras as sold | Camera: read it with keys, card, cable and paper in all states |
| Does a stop on the I2C before any start end with "done" (bit 0 of `I2C0_STA` (`0x90a4`))? | the sensors' start asks for such a stop ([sensors](camera/sensors.md#start)); the three steps with a "done" are known from stops that follow a start ([i2c](soc/i2c.md)) | Camera: the stop first thing after the set-up, with a limit on the wait |
| Which pin mux field is what, for those without a name (0, 1, 4, 6, 12, 13)? | fields and widths | Code of other devices with this chip |
| What do the registers `GPIOA_140` (`0x8140`), `GPIOA_180` (`0x8180`) of a bank set: strength, speed? | written at some pins | An oscilloscope on PB0's lamp (torch) |
| Which pins can raise a pin interrupt, and on which edge? | registers `PINT_MODE0` (`0x83c4`), `PINT_MODE1` (`0x83c8`) ([gpio](soc/gpio.md#pin-interrupts)) | Camera: PA7 with paper moved in and out, once each bit is set |
| Do the timers' PWM outputs work? | the steps and the pins, read in code ([timers](soc/timers.md#pwm-output)) | Camera: timer 0, choice 3: PB0, the lamp, dimmed |
| What are the other ADC channels? | 1, 3, 9, 11 are known | Camera: read all 16 with and without the cable |
| Does the UART receive on this camera, on any free pin? Does its output on PA7 read as described? | no input is known; nobody has read the output | An open camera, or a probe on the blue LED |
| Does PE2 follow its level bit with its bit in `GPIOA_FEN` (`0x8100`) set on any chip, as it does here? | the screen works so ([display](soc/display.md#set-up)) | Camera: clear the bit and see that the screen still works |

## Screen and pictures

| Question | What is known | Test |
|---|---|---|
| What are the options of an overlay, `COMP_5C` (`0xc85c`)? | `0x20` hides it, `0x08` and `0f` change nothing seen: [display](soc/display.md#0xc818-parts-on) | none planned |
| How is the **scaler** turned on? | at every ratio tried the picture kept its own size: [display](soc/display.md#the-scaler) | Camera: `COMP_SIZE` (`0xc820`) as in memory and a reduction, looked at. No code is known that asks for more than 1 to 1 |
| Does the compositor (display layers) take other formats than NV21? | no field for one is known, and the seven unexplained bits tried give none; overlays have 8 bits and a palette | none planned |
| In which order do the two bytes of a pixel go when sent as single bytes? | high byte first by the datasheet | Camera: a few pixels after `2c`, looked at |
| Which line is the panel refreshing? Where is the panel's read line? | only the start of a refresh is known. Command `0x45` returns the line (G), but no known pin is the read line: [screen](camera/screen.md#reading-back) | An open camera: follow the track of the panel's read line. Till then the time since the event stands for it |
| How far can the screen's bus clock go? | dividers 11 and 8 give a right picture (M), 11.8 and 8.9 ms for a full frame; the panel's datasheet allows 30 ns a byte, a divider of 5 | Camera: smaller values of `CLK_LCDDIV` (`0x887c`), look at the picture |
| Can the backlight go below half by switching? What does dimming save? | half at 50 Hz: [screen](camera/screen.md#backlight) | Camera: 30 to 45 Hz, looked at for flicker; an ammeter at the battery |

## Capture, JPEG, sound, card, USB

| Question | What is known | Test |
|---|---|---|
| Do the sensor's gain, contrast and white balance registers work here as on the other camera? | same ID, same table; the exposure ones do | Camera: write each and look |
| What do the error events of `DVP_PND` (`0xb00c`) mean each? | a mask | Camera: wrong clock, wrong size, one at a time |
| How is the second JPEG peripheral driven? What do the JPEG overlays' registers take? | their registers' places; how it scales and where its tables are ([jpeg](soc/jpeg.md#second-jpeg-peripheral)) | Code, then camera: its start sequence, output looked at on the computer |
| Which files does the JPEG decoder take: 4:4:4, greyscale, 4096 wide? | 4:2:0 and 4:2:2, up to 2048 x 1536, are what was given to it | Camera: a set of files, compared with a software decoder |
| How large a file can one encoding give, and do the seams of a file made of tiles show? | the code never asks for a tile wider than 4000 ([jpeg](soc/jpeg.md#enlarging-while-encoding)) | Camera: enlarge a picture to several sizes, whole and in tiles; open the files on the computer |
| What do the audio codec's registers 10 to 14 do? | values | Camera: play a tone, record it with a microphone, change one |
| Can sound be played and recorded at once? | separate DMAs | Camera |
| What are the smallest blocks and alignments of each DMA? | what works | Camera: smaller ones until it fails, for each |
| How fast is the card on this camera, and does the change to high speed always work? | measured on others | Camera: read and write 10 MB on several cards |
| Does a sector go to the card, or come from it, with bit 1 of `SD_CON` (`0x9880`) set? | the set-up leaves it set; every transfer seen came after something that cleared it ([sd](soc/sd.md#bit-1-of-0x9880-during-a-transfer)) | Camera, with a card that can be lost: after the set-up and the card's commands, read a sector, then write one, without clearing the bit; compare |
| What does `SD_EVENT` (`0x9884`) of the card's controller read: the kind of reply last written, bits 4 and 5? | the BootROM writes it whole, never reads it ([sd](soc/sd.md#registers)); code that reads it, changes one bit and writes it back also works, so the kind of reply probably reads 0 | Camera: read it after a command and after a transfer is started |
| Do the sound rates follow the CPU's clock on this camera as on the others, two thirds at 96 MHz? | measured on another camera at both clocks ([audio](soc/audio.md)) | Camera at 96 MHz: play a block of known length with code 6 and time it with timer 0 |
| Do USB endpoints 5 and 6 work? What is the second controller? What are the bits of `USBPHY_CON` (`0x9840`)? | [usb](soc/usb.md) | Camera: a test descriptor; the ROM's code at `0x105c68` |
| Does the flash key change what is **written**? | it changes what is read | Not on a camera's flash by accident: a changed command could erase. With a flash that can be lost only |
| What are the peripheral at `0x8980`, the second SPI, the parallel output for? | registers | Code of other devices with this chip |

## Printer

| Question | What is known | Test |
|---|---|---|
| What temperature is a value of the thermistor? | bands and pulses | An open camera: a thermometer on the head |
| How dark is a pass, does the darkness follow the passes in a straight line? | nothing measured | Print steps of grey, scan them |
| How much does the battery's voltage drop, and does the darkness suffer? | nothing measured | Camera: read channel 9 before and after lines of all black |
| Which edge of the clock does the head take the data on? | the data is steady across both | An oscilloscope; or change the data between the edges and look at a print |
| Can paper be moved back? | not tried | Camera: the phases in reverse order, with the paper held loosely |
| Dots to the millimetre, width, type of the head? | 384 dots | Measure a print with a ruler |
