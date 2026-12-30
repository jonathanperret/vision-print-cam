# Every register

All the special registers (SPRs) that any code for this chip is seen to read or write, in the order of their numbers.
A register is read with `l.mfspr` and written with `l.mtspr`: [memory-map.md](memory-map.md#registers).
The letters of the evidence are those of [../README.md](../README.md).

**Reading the table**

- *Register*: hexadecimal, without `0x`. Several in one row have the same meaning for several units. `a`–`b`: every fourth number from a to b.
- *Name*: the register's name, or the first and the last of a row's names ([how they are made](../README.md#names)); the fields' names are in [fields.md](fields.md). `LCD_60`, a name ending in the last digits of the number, is a register whose role is not known.
- *What*: bits are numbered from 0, the lowest; `14:10` is a field from bit 14 down to bit 10. Values in code font are hexadecimal, with `0x` when they are made of digits only ([../README.md](../README.md#how-things-are-written)).
- *Seen*: a value read on the camera, not a reset value: **no register was ever read right after power-on**, before the BootROM runs.
- *Known*: the evidence. **`?` means that the role, or an important part of it, is unknown.** A register nobody is seen to read may be write-only, or not: that was
  tested for a few only.

A number that is not here is not known to exist. Reading one that does not exist may or may not fault: registers 1 and 3 give `0x65803200`, then vector `0x20` at the next instruction, while `0x0300`, `0x0400`, `0x1c00` and `0x1d00` read with no exception (M;
[memory-map.md](memory-map.md)). Writing one does nothing (M).

## CPU, caches, storage (`0x0000`–`0x3fff`)

These are the CPU's own registers, in groups of `0x800`. Details: [cpu.md](cpu.md). In the public OpenRISC manual group 0 is the system group, 3 the data cache, 4 the instruction cache, 5 the multiply-accumulate unit, 9 the interrupt controller. The groups fit here, most of the numbers inside a group do not.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `0000`, `0001`, `0002` | `CPU_00`, `CPU_01`, `CPU_02` | In the manual: version, units present, CPU configuration. The same number in all three, so not to be decoded. A read of `CPU_01` (`0x0001`) (and of `0x0003`, which reads the same) is followed by vector `0x20` | `0x65803200` | M, G |
| `0005`, `0006` | `CPU_05`, `CPU_06` | In the manual: cache configuration | 0 | M, G |
| `0011` | `CPU_11` | In the manual: the status register. **Not here**: see `CPU_SR` (`0x0018`) | 0 | M |
| `0018` | `CPU_SR` | **Status register**. Bit 1 lets vector `0x50` in, bit 2 vector `0x80`; 9 compare flag, 10 carry, 11 overflow; 14 the vector base of `CPU_VBASE` (`0x0050`) counts (0: the BootROM's vectors) | `0x00008082` in a program started by the loader; bits 7 and 15 unknown | M |
| `0020` | `CPU_20` | In the manual the return address. Reads 0 here in an interrupt; saved and restored all the same by the ROM's handler | 0 | M |
| `0030` | `CPU_30` | In the manual the faulting address. What it holds here is unknown | – | ? |
| `0040` | `CPU_EPC` | **Return address** of an interrupt or exception; `l.rfe` jumps to it | `0x00100010` after an `l.rfe` | M |
| `0050` | `CPU_VBASE` | **Vector base**, counts when bit 14 of `CPU_SR` (`0x0018`) is set | – | M, F |
| `0400`–`043f` | `CPU_400`–`CPU_43C` | In the manual: copies of the CPU's registers. Not here | 0 | M |
| `1800` | `DCACHE_CON` | **Data cache control**: bit 0 on | – | F |
| `1804` | `DCACHE_04` | Data cache range operation, in code that nothing calls. Probably: invalidate without writing back | – | F, I |
| `1808` | `DCACHE_08` | Written with `0x02000000` before the data cache is switched on: empties it, changed lines are lost | – | F, M |
| `180c` | `DCACHE_WBADR` | Address of a range to **write back**; starts the operation | – | F, I |
| `1810` | `DCACHE_10` | Data cache range operation, seen used once at a start. Unknown | – | F, ? |
| `1814` | `DCACHE_WBINVADR` | Address of a range to **write back and invalidate**; starts the operation | – | F, I |
| `181c` | `DCACHE_LEN` | Lines of 16 bytes in the range, less one; at most 255. Written before each of the others | – | F |
| `2000` | `ICACHE_CON` | **Instruction cache control**: bit 0 on. Off and on alone keeps the old code | – | M |
| `2008` | `ICACHE_INV` | 0 written while the cache is off **empties the instruction cache** | – | M |
| `2800` | `SPR_2800` | Written by the ROM with bits 2 and 3 of `SPR_2804` (`0x2804`) (`0x103d68`), then read back. In the manual this group belongs to the multiply-accumulate unit; the ROM may only use it as a place to keep a number | – | F, ? |
| `2804` | `SPR_2804` | The same: the ROM keeps here what it sampled from PA3 and PE10 (`0x103d54`), after a copy of `SYS_08` (`0x8808`) | – | F, ? |

## Interrupt controller (`0x4800`–`0x4814`)

[interrupts.md](interrupts.md). The numbers of the lines are there.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `4800` | `PIC_IE` | **Enable**: bit n lets line n through | `0x00808000` in the USB loader | M |
| `4804` | `PIC_VEC` | **Vector**: bit n = 0 sends line n to vector `0x50`, 1 to `0x80` | 0 | M |
| `480c` | `PIC_PND` | **Pending**, read only as far as used: bits 0–4 the line for vector `0x50`, 16–20 for `0x80`; 24 a handler of `0x50` runs, 25 one of `0x80`, 26 one of `0x80` that interrupted `0x50` | `0000000f` with USB pending; 0 with nothing | M |
| `4814` | `PIC_14` | Bit 1 is set once at start-up by the cameras as sold. Unknown | – | F, ? |

## Pins (`0x8000`–`0x8388`)

[gpio.md](gpio.md). One register for each bank, 4 apart: `0` A, `4` B, `8` C, `c` D, `0x10` E added to the number; bit n is pin n of the bank.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `8000`, `8004`, `8008`, `800c`, `8010` | `GPIOA`, `GPIOB`, `GPIOC`, `GPIOD`, `GPIOE` | **Level**: read the pin, write the output | – | M, F |
| `8040`, `8044`, `8048`, `804c`, `8050` | `GPIOA_DIR`, `GPIOB_DIR`, `GPIOC_DIR`, `GPIOD_DIR`, `GPIOE_DIR` | **Direction**: 1 input, 0 output | – | M, F |
| `8080`, `8084`, `8088`, `808c`, `8090` | `GPIOA_PU`, `GPIOB_PU`, `GPIOC_PU`, `GPIOD_PU`, `GPIOE_PU` | **Pull-up**: 1 on | – | M, F |
| `80c0`, `80c4`, `80c8`, `80cc`, `80d0` | `GPIOA_PD`, `GPIOB_PD`, `GPIOC_PD`, `GPIOD_PD`, `GPIOE_PD` | **Pull-down**: 1 on | – | M, F |
| `8100`, `8104`, `8108`, `810c`, `8110` | `GPIOA_FEN`, `GPIOB_FEN`, `GPIOC_FEN`, `GPIOD_FEN`, `GPIOE_FEN` | Set for a pin that a peripheral drives, cleared for a pin the program drives | – | F, ? |
| `8140`, `8144`, `8148`, `814c`, `8150` | `GPIOA_140`, `GPIOB_140`, `GPIOC_140`, `GPIOD_140`, `GPIOE_140` | Cleared for a pin the program drives. Unknown | – | F, ? |
| `8180`, `8184`, `8188`, `818c`, `8190` | `GPIOA_180`, `GPIOB_180`, `GPIOC_180`, `GPIOD_180`, `GPIOE_180` | Written by code that nothing calls. Unknown | – | F, ? |
| `81c0`, `81c4`, `81c8`, `81cc`, `81d0` | `GPIOA_FORCEH`, `GPIOB_FORCEH`, `GPIOC_FORCEH`, `GPIOD_FORCEH`, `GPIOE_FORCEH` | Cleared for a pin the program drives. Set: nothing that was seen changes | – | M, F |
| `8200`, `8204`, `8208`, `820c`, `8210` | `GPIOA_FORCEL`, `GPIOB_FORCEL`, `GPIOC_FORCEL`, `GPIOD_FORCEL`, `GPIOE_FORCEL` | The same | – | M, F |
| `8280`, `8288` | `GPIO_280`, `GPIO_288` | Bits 14–26 and 0–12 of `GPIO_288` (`0x8288`) and 14–26 of `GPIO_280` (`0x8280`) are set, one by one, before the PSRAM is started ([ram.md](ram.md#the-pins)): probably the 13 lines to that chip | – | F, ? |
| `8340` | `PMUX_CON0` | **Pin mux 0–3**: 19:15 pin mux 0, 14:10 pin mux 1, 9:5 UART output (6 = PA7, 0 = none), 4:0 UART input | – | F |
| `8344` | `PMUX_CON1` | **Pin mux 4–11**: 24:22, 21:20 flash (1 = PA8, 10, 11; 2 = with PA9), 19:17, 16 SD card, 15:12 timer 3's output, 11:8 timer 2's, 7:4 timer 1's, 3:0 timer 0's. The second SPI writes 15:14 = 2 | – | F |
| `8348` | `PMUX_CON2` | **Pin mux 12–18**: 20, 19:17, 16:14 parallel output, 11:10 sensor clock (2 = PD10), 9:6 screen (13), 5:3 second I2C, 2:0 I2C (3 = PD13, PD15) | `00000b43` in the USB loader reached from the original firmware | F, M |
| `834c`, `8350` | `GPIO_34C`, `GPIO_350` | Bits set once at start-up by the cameras as sold. Unknown | – | F, ? |
| `8380`, `8384`, `8388`, `838c`, `8390` | `GPIOA_USE`, `GPIOB_USE`, `GPIOC_USE`, `GPIOD_USE`, `GPIOE_USE` | **Use as a pin**: set when the pin is configured, by the program or for the screen and I2C; not for the card's ([gpio](gpio.md)) | – | F |
| `83c0` | `PINT_IE` | **Pin interrupts**, enable by bit; line 7 | – | F |
| `83c4`, `83c8` | `PINT_MODE0`, `PINT_MODE1` | Pin interrupts, kind of event: four modes ([gpio.md](gpio.md#pin-interrupts)); which is which is not worked out | – | F, ? |
| `83cc` | `PINT_PND` | Pin interrupts: pending in bits 0–15; writing 1 << (n + 16) acknowledges | – | F |

## Clocks, supplies, reset, watchdog (`0x8804`–`0x88ec`)

[clocks-power.md](clocks-power.md), and [../camera/power.md](../camera/power.md) for the PMIC behind `PMIC_CON` (`0x88e0`).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `8804` | `SYS_04` | Data of the loader on a clocked port: the ROM reads it eight times for each word (`0x1033f4`) | – | F, I |
| `8808` | `SYS_08` | Bit 0, with bit 15 of `SYS_78` (`0x8878`), makes the ROM sample the pins that choose a loader (`0x103ce0`) | 0 | M, F |
| `880c` | `WDT_CON` | **Watchdog**: `0x5500` stops it; `0005000n` feeds it with time n (0–7); `0x39` resets the chip. Bit 4 read as 1: it runs. The ROM feeds it with `5001d` | `0000001d` whatever is written | M, F |
| `8814` | `SYS_14` | Four units of 1 to 3 bits, in code that nothing calls. Unknown | – | F, ? |
| `8838` | `SYS_38` | Set up by the ROM for a RAM chip (`0x103eb4`): bits 4, 5, 8, 11, 14–17, 18, 19 in steps with waits, 22:15 a value tried out one after the other. Read back bit 0. Probably a delay line | – | F, I |
| `8840` | `CLK_GAT0` | **Clock gates 0–31** ([clocks-power.md](clocks-power.md#clock-gates)), 1 = clock off: 0, 1, 2, 5 stop the CPU or the PSRAM, 4 and 8 DMA copy, 7 compositor (display layers), 10–13 timers 0–3, 14 I2C, 17 PMIC's bus, 19 UART, 20 flash SPI, 21 second SPI and parallel output, 22 SD card, 24 and 30 sound, 25 screen controller, 26 second JPEG peripheral, 27 sensor input, 28 USB controller, 29 ADC, 31 JPEG peripheral | – | M, F |
| `8844` | `CLK_GAT1` | **Clock gates 32–**: bit 0 USB, 1 the run-length encoder at `0xd000`, 2 rotation engine, 3 flash clock | – | M, F |
| `8848` | `CLK_CON0` | **Clock selection**: 1:0 the CPU's (clearing both on PLL1 freezes the camera), 5 cleared for the sensor clock, 9:8 cleared for sound, 16:14 = 5 for USB, 24 set for the 32 kHz oscillator, 26 sensor input option | `0x01000003` | M, F |
| `884c` | `CLK_CON1` | **Clock dividers**: 7:0 system, 12:8 sensor clock (288 MHz / (n + 1)), 27:24 = `b` for sound, 31 set for USB | `0x80000001` | M, F |
| `8850` | `CLK_CON2` | **Clock dividers and resets**: 1:0 with the CPU's clock, 16 USB transceiver reset, 25:24 and 27 USB, 26 sensor clock restart, 31:28 flash (1 and 3 both read it) | `0x13000001` | M, F |
| `8854` | `SYS_54` | `0x80000000` + n << 26, a sensor input option | – | F, ? |
| `8858` | `PLL1_CON` | **PLL1 control**: `0x1623` with `0b71b000` for 96 MHz, `0x1123` with `112a8800` for 144 MHz, `0x1163` with `0x04650000` without the 32768 Hz oscillator | `0x1123` | M, F |
| `885c` | `PLL1_RATE` | **PLL1 rate**, see above | `112a8800` | M, F |
| `8860`, `8864` | `PLL2_CON`, `PLL2_RATE` | **PLL2** control and rate: `0x1623` and `0bebc200` ([ram.md](ram.md#before-it-clocks)) | – | F |
| `8868` | `PWR_CON0` | **Analog supplies**: 4:0 voltage and 5 on, supply output 0 (the sensors'); 11:7 voltage and 12 on, supply output 1; 14:13 = 2; 15 the ADC's reference; 20:16 trim from the factory word (probably eFuse); 28 set by the ROM | – | F, M |
| `886c` | `PWR_CON1` | **Analog supplies** of the screen's reset (bit 10) and of sound (4:0, 9, 13:11, 22:19, 24, 31:30); 29:27 with supply output 2 | – | F, ? |
| `8870` | `PWR_CON2` | **Sound's analog stage**, switched on in steps: bits 0, 1, 2, 5, 8, 9 | – | F, ? |
| `8874` | `PWR_CON3` | 7:0 the loudspeaker's amplifier (`bb` with a level above 0, 0 with level 0), 8 pulls the screen's reset low, 9 set with sound | – | F, M |
| `8878` | `SYS_78` | Bit 15: the ROM samples the pins that choose a loader, then clears it. Bit 13 set by the ROM before a change of clock (`0x1044c8`). The rest unknown | `00007fff` | M, F, ? |
| `887c` | `CLK_LCDDIV` | **Screen bus divider**: (n − 1) << 2; n = 11 for this camera's panel | – | F |
| `8880` | `RST_CON0` | **Resets**, 0 = held in reset: bit 1 second JPEG peripheral, 2 JPEG peripheral, 3 rotation engine, 4 the run-length encoder at `0xd000`. The rotation engine also runs where bit 3 was never written | – | F |
| `8884` | `RST_CON1` | Bit 0 cleared then set before the PSRAM is started: probably its controller's reset | – | F, I |
| `88dc` | `SYS_DC` | `0x60` is written once at the start of the cameras as sold. Unknown | – | F, ? |
| `88e0` | `PMIC_CON` | **PMIC bus, control**: 0 a second has passed, 1 the alarm has come, 3 busy, 6 on, 8 select, 9 interrupt each second, 10 interrupt at the alarm, 21 external power is there; 2 unknown | – | F, M |
| `88e4` | `PMIC_CPND` | PMIC bus, acknowledge: 1 written clears bit 0, 1 or 2 of `PMIC_CON` (`0x88e0`) | – | F |
| `88ec` | `PMIC_DATA` | PMIC bus, **data**: writing sends a byte, then it holds the byte received | – | F, M |

## DMA copy (`0x8900`–`0x892c`)

[copy.md](copy.md). Three channels of the same layout.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `8900`, `8910`, `8920` | `DMA0_CON`, `DMA1_CON`, `DMA2_CON` | **Control**: 0 on, 1 done, 3 written 1 acknowledges | – | F, M |
| `8904`, `8914`, `8924` | `DMA0_SADR`, `DMA1_SADR`, `DMA2_SADR` | Source address | – | F, M |
| `8908`, `8918`, `8928` | `DMA0_DADR`, `DMA1_DADR`, `DMA2_DADR` | Destination address | – | F, M |
| `890c`, `891c`, `892c` | `DMA0_LEN`, `DMA1_LEN`, `DMA2_LEN` | Length in bytes less one; **starts the copy** | – | F, M |

## Time stamp peripheral and rotation engine (`0x8980`–`0x89a8`)

[copy.md](copy.md), "Rotation engine". `SPR_8980` (`0x8980`) to `SPR_8988` (`0x8988`) are used beside the sensor input and get screen or picture coordinates; what they do is not worked out.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `8980` | `SPR_8980` | Bit 0 on, 1 and 2 options | – | F, ? |
| `8984` | `SPR_8984` | Two coordinates: y (even) << 16, x (multiple of 4) | – | F, ? |
| `8988` | `SPR_8988` | Two coordinates, or 0 | – | F, ? |
| `898c` | `ROT_CON` | **Rotation engine, control**: 0 on, 1 one plane of bytes only, 2 interrupt, 31 start | – | F, M |
| `8990`, `8994` | `ROT_SYADR`, `ROT_SUVADR` | Source: brightness plane, colour plane; multiples of 64 | – | F |
| `8998`, `899c` | `ROT_DYADR`, `ROT_DUVADR` | Destination: the same; multiples of 32 | – | F |
| `89a0` | `ROT_SIZE` | (height − 1) << 16, width − 1 | – | F |
| `89a4` | `ROT_STRIDE` | Bytes from line to line, divided by 4, of both sides | – | F |
| `89a8` | `ROT_PND` | Bit 0 done; written back to acknowledge. Line 23 | – | F |

## Flash SPI (`0x9000`–`0x900c`)

[spi-flash.md](spi-flash.md). Goes on at `SPI0_START` (`0x9244`).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9000` | `SPI0_CON` | **Control**: 0 on, 1 DMA, 5 the key counts, 7 receive, 14 deselect the chip. Set up with `0x01115005` | `0x01115084` | M, F |
| `9004`, `9008` | `SPI0_04`, `SPI0_08` | Written 0. The ROM also reads `SPI0_08` (`0x9008`). Unknown | – | F, ? |
| `900c` | `SPI0_DMACON` | **DMA mode**: 0, 2 and 7 set for a reading (`0x85`), `0x05` for a writing; 19:18 cleared at the end | – | F |

## Second SPI and parallel output (`0x9010`–`0x903c`)

[copy.md](copy.md), "Second SPI" and "Parallel output". The ROM's loaders 7 and 8 use the SPI.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9010` | `SPI1_CON` | Second SPI, **control**: 0 on, 5 receive, 7 done; 2 and 4 mode | – | F |
| `9014` | `SPI1_DATA` | Second SPI, data | – | F |
| `9018` | `SPI1_BAUD` | Second SPI, divider: CPU clock / (2 f) − 1 | – | F |
| `901c` | `SPI1_DMALEN` | Second SPI, words of DMA less one; starts it | – | F |
| `9020` | `SPI1_DMAADR` | Second SPI, address of DMA | – | F |
| `9024` | `PAR_CON` | Parallel output, control | – | F |
| `9028` | `PAR_DATA` | Parallel output, value | – | F |
| `902c` | `PAR_BAUD` | Parallel output, divider | – | F |
| `9030` | `PAR_PND` | Parallel output, bit 0 done and its acknowledge. Line 26 | – | F |
| `9034` | `PAR_RDATA` | Parallel output, what was read | – | F |
| `9038` | `PAR_DMALEN` | Parallel output, words of DMA; starts it | – | F |
| `903c` | `PAR_DMAADR` | Parallel output, address of DMA | – | F |

## UART and I2C (`0x9080`–`0x90e0`)

[uart.md](uart.md), [i2c.md](i2c.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9080` | `UART0_CON` | UART **control**: bit 4 on | – | F |
| `9084` | `UART0_BAUD` | UART **divider**: CPU clock / rate − 1; for 115200, 1249 at 144 MHz, 832 at 96 MHz. Reads 0 whatever it holds | 0 | M, F |
| `9088` | `UART0_DATA` | UART **data** | – | F |
| `908c` | `UART0_STA` | UART **status**: 0 a byte has come, 1 the byte is sent; writing `0x10` acknowledges the first, `1` the second | – | F |
| `9090` | `I2C0_BAUD` | I2C **divider**: CPU clock / (5 f) − 1 | – | F, M |
| `9094` | `I2C0_CON` | I2C **control**: bit 7 on | – | F, M |
| `9098` | `I2C0_RDATA` | I2C, byte received | – | F, M |
| `909c` | `I2C0_WDATA` | I2C, byte to send | – | F, M |
| `90a0` | `I2C0_CMD` | I2C **command**: `0x80` start, `0x10` send, `0x28` receive the last byte, `0x40` stop; bit 0 acknowledges | – | F, M |
| `90a4` | `I2C0_STA` | I2C **status**: 0 done, 7 not acknowledged by the other side | – | F, M |
| `90cc` | `I2C1_BAUD` | Second I2C: divider, as `I2C0_BAUD` (`0x9090`) | – | F |
| `90d0` | `I2C1_CON` | Second I2C: control | – | F |
| `90d4` | `I2C1_RDATA` | Second I2C: byte received | – | F |
| `90d8` | `I2C1_WDATA` | Second I2C: byte to send | – | F |
| `90dc` | `I2C1_CMD` | Second I2C: command | – | F |
| `90e0` | `I2C1_STA` | Second I2C: status | – | F |

## Sound and ADC (`0x9100`–`0x9178`)

[audio.md](audio.md), [adc.md](adc.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9100` | `MIC_CON` | Microphone **control**: 0 record, 1 analog part on, 2 and 3 take the address and length, 14 set, 21:16 the rate (hex `0x17` 16 kHz, `0b` 32 kHz) | – | F, M |
| `9104` | `MIC_04` | Microphone: written `007c0002` | – | F, ? |
| `9108` | `MIC_ADR` | Microphone: address of the next block | – | F, M |
| `910c` | `MIC_LEN` | Microphone: words of the next block, less one | – | F, M |
| `9110` | `MIC_GAIN0` | Microphone: `780a0000` + a gain | – | F, I |
| `9114` | `MIC_STA` | Microphone **status**: 0 block full, 1 block half full, 2 **the microphone is ready to start** (not a state of the buffer); writing `0x100`, `0x200`, `0x400` acknowledges them; 17:16, 30, 31 switch parts on | – | F, M |
| `9118` | `MIC_GAIN1` | Microphone: gains (`5550000f` and others), bits 0 and 3 on | – | F, I |
| `911c` | `MIC_1C` | Microphone: written `0x40003000` | – | F, ? |
| `9120` | `MIC_20` | Microphone: written `0x01007800` | – | F, ? |
| `9140` | `SPK_CON` | Loudspeaker **mode**: `202c` while playing, `0x10020` idle | – | F |
| `9144` | `SPK_LEN` | Loudspeaker: words of the next block, less one | – | F, M |
| `9148` | `SPK_ADR` | Loudspeaker: address of the next block | – | F, M |
| `914c` | `SPK_CMD` | Loudspeaker: `8` starts; `7` stops and acknowledges | – | F, M |
| `9150` | `SPK_STA` | Loudspeaker **status**: 2 nothing left to play; 0 and 1 not known | – | F, M |
| `9158` | `SPK_CNT` | Loudspeaker: samples of the next block; reads as the samples left | – | F, M |
| `915c` | `CODEC_CMD` | **Codec's registers**: 31 busy, 30 write, 29:24 number, 23:0 value | – | F, M |
| `9160` | `CODEC_RDATA` | Value read from the codec | – | F, M |
| `9170` | `ADC_CON` | ADC **control**: 3:0 channel, 4 on, 6 busy, 7 start (when it goes up), 11:8 the channel after this conversion if 12 is set | – | M, F |
| `9174` | `ADC_BAUD` | ADC **divider**: CPU clock / (2 f) − 1; for 1 MHz, 71 at 144 MHz, 47 at 96 MHz. Write only | – | F |
| `9178` | `ADC_DATA` | ADC **result**, 10 bits | – | M |

## Flash SPI, DMA (`0x9244`–`0x927c`)

[spi-flash.md](spi-flash.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9244` | `SPI0_START` | **Start**: `1` one byte, `0x20000` then `2` a DMA transfer; set up with `03ff0000` | – | F, M |
| `9248` | `SPI0_PND` | **Done**: bit 0 the byte, bit 1 the DMA transfer | – | F, M |
| `924c` | `SPI0_BAUD` | **Divider**: 36 MHz / f − 1 | – | F |
| `9250` | `SPI0_DATA` | **Data**, one byte | – | F, M |
| `9254` | `SPI0_DMALEN` | DMA: words less one | – | F, M |
| `9258` | `SPI0_DMAADR` | DMA: address in RAM | – | F, M |
| `925c` | `SPI0_25C` | DMA: `0x06000000` written before each transfer | – | F, ? |
| `9260` | `SPI0_260` | 16-bit check value (a CRC, I) of what the flash sends while bit 4 of `SPI0_CON` (`0x9000`) is set; `ffff` to start (`0x103b34`, compared at `0x1006e8`) | – | F, ? |
| `9264` | `SPI0_KEYFB` | **Key feedback**: the polynomial of the sequence that changes what is read | – | M |
| `9268` | `SPI0_KEY` | **Key state**: moves on with each word or byte while bit 5 of `SPI0_CON` (`0x9000`) is set; 0 changes nothing | – | M |
| `926c`, `9270` | `SPI0_26C`, `SPI0_270` | Written `0fffffff` at the set-up | – | F, ? |
| `9274`, `9278`, `927c` | `SPI0_274`, `SPI0_278`, `SPI0_27C` | Written 0 at the set-up; the ROM writes the first two for a DMA (`0x101220`) | – | F, ? |

## Order of access to the PSRAM (`0x9280`–`0x92e0`)

That they decide who gets the RAM first (bus arbitration) is inferred from their form, a priority and a limit for each of twelve users. The values written once at the start of the cameras as sold, with which everything in these pages was measured (F):
`ARB_24` (`0x92a4`) = `00001ef1`, `ARB_34` (`0x92b4`) = `0x00001081`, `ARB_38` (`0x92b8`) = `0x00001189`, `ARB_40` (`0x92c0`) = `0x00001399`, `ARB_44` (`0x92c4`) = `000014a1`, `ARB_48` (`0x92c8`) = `138815a1`, `ARB_4C` (`0x92cc`) = `000016b1`, `ARB_50` (`0x92d0`) = `000017b9`, `ARB_54` (`0x92d4`) = `000018c1`, `ARB_58` (`0x92d8`) = `000019d1`, `ARB_5C` (`0x92dc`) = `00001ad1`, `ARB_60` (`0x92e0`) = `09c41bd1`.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9280` | `ARB_00` | One bit for each of the same users? Bit 12 is set for the SD card ([sd.md](sd.md#set-up)) | – | F, ? |
| `92a4`, `92b4`, `92b8`, `92c0`, `92c4`, `92c8`, `92cc`, `92d0`, `92d4`, `92d8`, `92dc`, `92e0` | `ARB_24`, `ARB_34`, `ARB_38`, `ARB_40`, `ARB_44`, `ARB_48`, `ARB_4C`, `ARB_50`, `ARB_54`, `ARB_58`, `ARB_5C`, `ARB_60` | One user each: 31:16 a limit, 15:8 a code of its own (`0x10`–`0x1e`), 7:3 a priority, 0 on. Which user is which is not worked out | – | F, ? |

## Timers (`0x9800`–`0x983c`, `0x98a8`–`0x98b4`, `0x9900`–`0x9908`)

[timers.md](timers.md). Four timers of the same layout, 10 apart. **Timer 0 is the 32768 Hz counter.**

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9800`, `9810`, `9820`, `9830` | `TMR0_CON`, `TMR1_CON`, `TMR2_CON`, `TMR3_CON` | **Control**: 0 and 3 set to run and interrupt, 1 PWM output mode, 10:8 = 7 the 32768 Hz oscillator (timer 0), 13:11 divider by 2^n | `TMR0_CON` (`0x9800`) = `0x701` after the ROM | M, F |
| `9804`, `9814`, `9824`, `9834` | `TMR0_CNT`, `TMR1_CNT`, `TMR2_CNT`, `TMR3_CNT` | **Count**. Timer 0: 14 bits at 32768 Hz | – | M |
| `9808`, `9818`, `9828`, `9838` | `TMR0_PR`, `TMR1_PR`, `TMR2_PR`, `TMR3_PR` | **Period** less one; `3fff` for timer 0 | `TMR0_PR` (`0x9808`) = `3fff` | M, F |
| `980c`, `981c`, `982c`, `983c` | `TMR0_CMP`, `TMR1_CMP`, `TMR2_CMP`, `TMR3_CMP` | **Compare**, for the PWM output | – | F |
| `98a8`, `98ac`, `98b0`, `98b4` | `TMR0_STA`, `TMR1_STA`, `TMR2_STA`, `TMR3_STA` | **Status** of timers 0–3: writing it with bit 5 set acknowledges the interrupt; `0x30` written for the PWM output | – | F |
| `9900` | `FRC_CON` | **Free-running counter**: `0x42` clears and starts, `0x40` stops | – | F |
| `9904` | `FRC_PR` | Free-running counter: limit, `ffffffff` | – | F |
| `9908` | `FRC_CNT` | Free-running counter: count, 32 bits, at the CPU's clock; written only while it is stopped | – | M, F |

## USB transceiver and packets (`0x9840`–`0x9870`)

[usb.md](usb.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9840` | `USBPHY_CON` | **Transceiver control**: many bits, set in steps ([usb.md](usb.md#start); ROM `0x105d20`). Bit 8 set by the ROM if bit 0 of the third factory word is 1. 31:30 read 0 when the ROM may serve this controller (`0x1038cc`). Bits 0, 2, 18, 19 cleared to let go of the bus | – | F, ? |
| `9844` | `USBEP_PKT` | **Packet to send**: 12:0 length, bit 13 + n endpoint n. Read: bit 19 + n which of the two buffers is next for sending on n; 26 for receiving on 1 | – | M, F |
| `984c` | `USBEP_ADR0` | Endpoint 0: address of its packets, `0x8000` | – | F, M |
| `9850`, `9858`, `9860`, `9868` | `USBEP_TXADR1`, `USBEP_TXADR2`, `USBEP_TXADR3`, `USBEP_TXADR4` | Endpoints 1–4: address of the packets **to** the computer (that of 3 not tried) | – | F, M |
| `9854` | `USBEP_RXADR1` | Endpoint 1: address of the packets **from** the computer | – | F, M |
| `9870` | `USBPHY_30` | Transceiver: 31:30 = 2 (ROM `0x105ecc`) | – | F, ? |

## SD card (`0x9880`–`0x989c`)

[sd.md](sd.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `9880` | `SD_CON` | **Control and state**: 0 on, 1 watch whether the card is busy (set at the set-up, cleared before a receiving; its part in a sending is not known), 2 four data lines; read: 11 and 16 transfer errors, 15 data done, 17 command done, 19 no reply, 20 card ready, 22:21 = 2 sector taken | – | F, M |
| `9884` | `SD_EVENT` | **Event**: writing the low bits sends the command (1 short reply, 2 none, 3 long, 5 short and wait), 4 receives data; 15 and 17 written 1 acknowledge | 0 | F, M |
| `9888` | `SD_BAUD` | **Divider**, 8 bits: CPU clock / f − 1; 239 to identify a card at 144 MHz (600 kHz) | – | F, M |
| `988c` | `SD_REPLYADR` | Address of a long reply, `0x2000` | – | F, M |
| `9890` | `SD_DMAADR` | DMA: address in RAM | – | F, M |
| `9894` | `SD_DMALEN` | DMA: bytes; 0 at the end of a transfer | – | F, M |
| `9898` | `SD_CMD` | **Command**: number + `0x40` | – | F, M |
| `989c` | `SD_ARG` | **Argument**; then the short reply | – | F, M |

## Memory chip set-up and factory words (`0x98c0`–`0x98cc`, `0x9940`–`0x9948`)

ROM only.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `98c0` | `RAMSET_00` | Set-up of a RAM chip (`0x103d94`): control, from the caller's record, then bit 7 | – | F, I |
| `98c4` | `RAMSET_04` | The same: commands `0x11`, `0x16`, `0x13`, `0x12` one after the other; bit 6 done | – | F, ? |
| `98c8` | `RAMSET_08` | The same: from the caller's record | – | F, ? |
| `98cc` | `RAMSET_0C` | The same: a word that goes with command `0x13` | – | F, ? |
| `9940` | `FACT_DATA` | **Factory words**: write 0, wait for bit 3 of `FACT_CON` (`0x9944`), read a word; three times (`0x1039d0`). The first, XORed with `5e0651f1`, is the flash key the start-up passes on; the second and third hold trims for the battery's reference and for `PWR_CON0` (`0x8868`) | not read by a program on this camera; the ROM's copies were ([clocks-power](clocks-power.md)) | M, F, I |
| `9944` | `FACT_CON` | Factory words: 0 on, 3 done, 1, 2 cleared before; 9 set at the end | – | F, I |
| `9948` | `FACT_BAUD` | Factory words: divider, written `a` | – | F, I |

## USB controller (`0xa000`–`0xa180`)

[usb.md](usb.md). A Mentor MUSB: byte register n of its manual is at `0xa000` + 4 n. The names are the manual's. Registers from `USB0_TXMAXP` (`0xa040`) to `USB0_RXCOUNTH` (`0xa064`) are those of the endpoint chosen in INDEX. The ROM reaches them through a table (`0x106794`).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `a000` | `USB0_FADDR` | `FADDR`: the address the computer gave | – | M, F |
| `a004` | `USB0_POWER` | `POWER`: 4 high speed is on, 5 high speed allowed, 6 connect | – | M, F |
| `a008` | `USB0_INTRTX` | `INTRTX`: bit n, endpoint n has sent; bit 0 endpoint 0 | – | F, G |
| `a010` | `USB0_INTRRX` | `INTRRX`: bit n, endpoint n has received | – | F, G |
| `a018`, `a01c` | `USB0_INTRTXE`, `USB0_INTRTXEH` | `INTRTXE`: which of the first may interrupt, low and high byte | – | F, G |
| `a020`, `a024` | `USB0_INTRRXE`, `USB0_INTRRXEH` | `INTRRXE`: which of the second, low and high byte | – | F, G |
| `a028` | `USB0_INTRUSB` | `INTRUSB`: 0 suspend, 1 resume, 2 reset | – | F, G |
| `a02c` | `USB0_INTRUSBE` | `INTRUSBE`: which of these may interrupt | – | F, G |
| `a038` | `USB0_INDEX` | `INDEX`: the endpoint chosen | – | F, M |
| `a03c` | `USB0_TESTMODE` | `TESTMODE`: 0 | – | F, G |
| `a040`, `a044` | `USB0_TXMAXP`, `USB0_TXMAXPH` | `TXMAXP`: largest packet to send, low and high byte | – | F, M |
| `a048` | `USB0_TXCSRL` | `TXCSRL`, or `CSR0` with endpoint 0: see usb.md | – | F, M |
| `a04c` | `USB0_TXCSRH` | `TXCSRH`: 5 send, 6 isochronous | – | F, M |
| `a050`, `a054` | `USB0_RXMAXP`, `USB0_RXMAXPH` | `RXMAXP`: largest packet to receive | – | F, M |
| `a058` | `USB0_RXCSRL` | `RXCSRL`: 0 a packet is there, 4 drop it, 5 stall, 7 count from DATA0 | – | F, M |
| `a05c` | `USB0_RXCSRH` | `RXCSRH` | – | F, G |
| `a060`, `a064` | `USB0_RXCOUNT`, `USB0_RXCOUNTH` | `RXCOUNT`: bytes received | – | F, M |
| `a080` | `USB0_FIFO0` | Endpoint 0's data, byte by byte | – | M |
| `a180` | `USB0_180` | 3 is written once at the start of the cameras as sold. Offset `0x60`: the soft reset in some versions of the manual | – | F, G, ? |

## Screen controller (`0xa800`–`0xa86c`)

[display.md](display.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `a800` | `LCD_CON` | **Control**: 0 on, 1 send, 4 on during use, 5 wait for the tearing-effect (TE) line, 6 option | – | F, M |
| `a804` | `LCD_PND` | **Events**: 0–4 (3 frame sent, 4 TE line); writing bit 8 + n acknowledges, 16 + n lets it interrupt (line 4); 7 and 15 another one; 23 set; 31 ready for a byte | – | F, M |
| `a808` | `LCD_PULSE` | Bus pulse length less one; 6 for this camera's panel | – | F |
| `a80c` | `LCD_0C` | Polarities and options; `0x44` here | – | F, ? |
| `a810` | `LCD_10` | Which data lines count (low 24 bits, `ff`) and options (31:24, `0x09`) | – | F, ? |
| `a814`, `a818`, `a81c`, `a820`, `a824`, `a828`, `a82c`, `a830`, `a834`, `a838` | `LCD_14`, `LCD_18`, `LCD_1C`, `LCD_20`, `LCD_24`, `LCD_28`, `LCD_2C`, `LCD_30`, `LCD_34`, `LCD_38` | Written 0 here. Probably for panels with sync lines | – | F, ? |
| `a840`, `a844` | `LCD_WIDTH`, `LCD_HEIGHT` | Width, height | – | F, M |
| `a848`, `a84c` | `LCD_WIDTHM1`, `LCD_HEIGHTM1` | Width − 1, height − 1 | – | F, M |
| `a854` | `LCD_LEN` | Bytes to send, less one | – | F, M |
| `a858` | `LCD_DATA` | **One byte** to the panel; wait for bit 31 of `LCD_PND` (`0xa804`) after | – | F, M |
| `a85c` | `LCD_PACK` | How a pixel is cut into bytes: `0x02100008` for RGB565, bit 31 inverts | – | F, M |
| `a860`, `a864` | `LCD_60`, `LCD_64` | Written 0 here | – | F, ? |
| `a868`, `a86c` | `LCD_68`, `LCD_6C` | More of the cutting: 0 here | – | F, ? |

## Sensor input (`0xb000`–`0xb1e8`)

[capture.md](capture.md). The camera interface (DVP).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `b000` | `DVP_CON` | **Control**: 0 on, 1 and 2 polarities, 3 option, 7:6 type − 1, 9:8 order of the bytes, 11:10, 15:12, 18:17, 25:22, 29:26 options | – | F, M |
| `b004` | `DVP_PARTS` | **Parts on**: 16 window of the smaller picture, 17 scaler, 18 and 19 second reduction, 20–22 more | – | F |
| `b008` | `DVP_UPD` | Bit 19 written: take the settings; reads 0 once they are taken | – | F, M |
| `b00c` | `DVP_PND` | **Events**: 0 raw picture done, 1 scaled picture done, 3 frame start, 15:14, `e0970` errors; writing 1 acknowledges | – | F, M |
| `b014` | `DVP_IE` | Events that may interrupt (line 14); 31 all of them | – | F, M |
| `b018` | `DVP_XFER` | **Transfers on**: 18 the next scaled picture, 21 it needs 18 each time, 19 and 20 to the second JPEG peripheral, 16 and 30:28 raw ones, 17 | – | F, M |
| `b01c` | `DVP_SIZE` | (height − 1) << 16, width − 1 of the sensor's picture | – | F, M |
| `b020`, `b024` | `DVP_WINSTART`, `DVP_WINEND` | Window: start, end | – | F |
| `b028`, `b02c` | `DVP_SWINX`, `DVP_SWINY` | Window of a smaller picture, x and y | – | F |
| `b030`, `b034` | `DVP_SCAX`, `DVP_SCAY` | Part to scale, x and y: end << 16, start | – | F, M |
| `b038`, `b03c` | `DVP_38`, `DVP_3C` | Second reduction, x and y | – | F, ? |
| `b040`, `b044`, `b048`, `b04c` | `DVP_RAW1ADR0`, `DVP_RAW1ADR1`, `DVP_RAW1STRIDE`, `DVP_RAW1LEN` | Raw picture, second set: two addresses, bytes in a line, bytes in all | – | F |
| `b050`, `b054`, `b058`, `b05c` | `DVP_RAW0ADR0`, `DVP_RAW0ADR1`, `DVP_RAW0STRIDE`, `DVP_RAW0LEN` | Raw picture, first set: the same | – | F |
| `b060`, `b064` | `DVP_YADR`, `DVP_UVADR` | **Scaled picture**: address of brightness, of colour | – | F, M |
| `b068` | `DVP_STRIDE` | Bytes from line to line of the scaled picture | – | F, M |
| `b070` | `DVP_70` | Written by code of the raw picture path. Unknown | – | F, ? |
| `b180` | `DVP_SCASIZE` | height << 16, width of the scaled picture | – | F, M |
| `b184`, `b188` | `DVP_XSCALE`, `DVP_YSCALE` | Ratios, x and y: (source << 16) / (target / 2) | – | F, M |
| `b18c`–`b1e8` | `DVP_COEF0`–`DVP_COEF23` | The scaler's 24 filter words | – | F, M |

## Second JPEG peripheral (`0xb800`–`0xb954`)

[jpeg.md](jpeg.md), "Second JPEG peripheral". It compresses the sensor's picture as it comes. Its first registers have the places of those of the first one (`0xb800` + n for `0xc000` + n), from which the names are taken.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `b800` | `JPEG1_CON1` | **Control**: 8 start, 9 stop, 10 picture from RAM, 20:19 mode, 26:23 number of the quantizer | – | F |
| `b80c` | `JPEG1_SIZE0` | Size of the file's picture: width << 16, height | – | F |
| `b810`, `b814` | `JPEG1_OBAS`, `JPEG1_OEND` | Output: start; end with bits 29:28 set | – | F |
| `b818` | `JPEG1_OPTR` | Output: where it is | – | F, I |
| `b81c` | `JPEG1_OLTA` | Output: end of the last picture | – | F, I |
| `b820`, `b824` | `JPEG1_IBAS`, `JPEG1_IEND` | Input: brightness, colour | – | F |
| `b830` | `JPEG1_HCNT` | Written with the set-up; `JPHCNT` in the first one | – | F, I |
| `b83c` | `JPEG1_INTCON` | Interrupt choice (line 16) | – | F |
| `b840` | `JPEG1_FLG` | **Flags**: 0 and 6 done, 3 and 7 errors, 4, 11:9 | – | F |
| `b850`, `b854`, `b858`, `b85c`, `b860`, `b864`, `b868`, `b86c`, `b870`, `b874` | `JPEG1_TINF`, `JPEG1_T0SIZE`, `JPEG1_T1SIZE`, `JPEG1_T2SIZE`, `JPEG1_T0POS`, `JPEG1_T1POS`, `JPEG1_T2POS`, `JPEG1_T0BASE`, `JPEG1_T1BASE`, `JPEG1_T2BASE` | Overlays burnt into the picture: colours and on, sizes, places, addresses | – | F, I |
| `b878` | `JPEG1_SIZE1` | Size before scaling | – | F |
| `b87c`, `b880` | `JPEG1_XSCALE`, `JPEG1_YSCALE` | Ratios, x and y: source / target, `0x10000` for 1 | – | F |
| `b884`–`b8a0`, `b8c4`–`b940` | `JPEG1_COEF0`–`JPEG1_COEF7`, `JPEG1_COEF8`–`JPEG1_COEF39` | The scaler's 40 filter words | – | F |
| `b8a4` | `JPEG1_ELINECNT` | A count of lines, as `JPELINECNT` | – | F, I |
| `b8b0` | `JPEG1_FLG_CLR` | Clears flags | – | F |
| `b94c`, `b950`, `b954` | `JPEG1_14C`, `JPEG1_150`, `JPEG1_154` | A fourth overlay | – | F, I |

## JPEG peripheral (`0xc000`–`0xc148`)

[jpeg.md](jpeg.md). The names are the maker's, from a text of the cameras' original firmware.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `c000` | `JPEG0_CON1` | `JPCON1`, **control**: 0 on, 5 decode, 6 and 29 start decoding, 8 start encoding, 7 stop, 16 vertical colour sampling 1, 26:23 quantizer number | – | F, M |
| `c004` | `JPEG0_CON2` | `JPCON2` | – | F, ? |
| `c008` | `JPEG0_CON3` | `JPCON3`, only printed | – | F, ? |
| `c00c` | `JPEG0_SIZE0` | `JPSIZE0`: width << 16, height of the file's picture | – | F, M |
| `c010`, `c014` | `JPEG0_OBAS`, `JPEG0_OEND` | `JPOBAS`/`JPOYADR`, `JPOEND`/`JPOUVADR`: encoding, start and end of the file (end with 29:28 set); decoding, brightness and colour | – | F, M |
| `c018` | `JPEG0_OPTR` | `JPOPTR`: where the output is | – | F |
| `c01c` | `JPEG0_OLTA` | `JPOLTA`: end of the file written, rounded up to 8 | – | F, M |
| `c020`, `c024` | `JPEG0_IBAS`, `JPEG0_IEND` | `JPIBAS`/`JPIYADR`, `JPIEND`/`JPIUVADR`: decoding, start and end of the file (end 0: none given); encoding, brightness and colour | – | F, M |
| `c028` | `JPEG0_IPTR` | `JPIPTR` | – | F |
| `c02c` | `JPEG0_UBIT` | `JPUBIT`: bits to skip in the first word, 0, 8, 16 or 24 | – | F, M |
| `c030` | `JPEG0_HCNT` | `JPHCNT`: `0x03000258` for encoding | – | F, ? |
| `c034` | `JPEG0_DRI` | `JPDRI`: restart interval | – | F, M |
| `c038` | `JPEG0_BSHADDR` | `JPBSHADDR`, only printed | – | F, ? |
| `c03c` | `JPEG0_INTCON` | `JPINTCON`: `0x80000160` decoding, `0x80000055` encoding | – | F |
| `c040` | `JPEG0_FLG` | `JPFLG`, **flags**: 6 done; errors `0x3120` decoding, `0x89` encoding | – | F, M |
| `c044`, `c048` | `JPEG0_LS`, `JPEG0_ES` | `JPLS`, `JPES`, only printed | – | F, ? |
| `c04c` | `JPEG0_COM` | `JPCOM`: tables of the three components and vertical sampling | – | F, M |
| `c050` | `JPEG0_TINF` | `JPTINF`: colour of the overlays, bit 26 − n overlay n on | – | F, I |
| `c054`, `c058`, `c05c` | `JPEG0_T0SIZE`, `JPEG0_T1SIZE`, `JPEG0_T2SIZE` | `JPT0SIZE`…: sizes of the three overlays | – | F |
| `c060`, `c064`, `c068` | `JPEG0_T0POS`, `JPEG0_T1POS`, `JPEG0_T2POS` | `JPT0POS`…: their places | – | F |
| `c06c`, `c070`, `c074` | `JPEG0_T0BASE`, `JPEG0_T1BASE`, `JPEG0_T2BASE` | `JPT0BASE`…: their addresses | – | F |
| `c078` | `JPEG0_SIZE1` | `JPSIZE1`: size in RAM: decoding, after scaling; encoding, before | – | F, M |
| `c07c`, `c080` | `JPEG0_XSCALE`, `JPEG0_YSCALE` | `JPXSCALE`, `JPYSCALE`: source / target, `0x10000` for 1 | – | F, M |
| `c084`–`c0a0`, `c0c4`–`c140` | `JPEG0_COEF0`–`JPEG0_COEF7`, `JPEG0_COEF8`–`JPEG0_COEF39` | The scaler's 40 filter words, the first eight apart | – | F, M |
| `c0a4` | `JPEG0_ELINECNT` | `JPELINECNT`: lines ready to encode; written 8 then 800 | – | F, I |
| `c0a8`, `c0ac` | `JPEG0_DCXCROP`, `JPEG0_DCYCROP` | `JPDCXCROP`, `JPDCYCROP`, only printed: a crop when decoding | – | F, I |
| `c0b0` | `JPEG0_FLG_CLR` | `JPFLG_CLR`: clears flags; `ffc` or all | – | F, M |
| `c0b4` | `JPEG0_PAUSECNT` | `JPPAUSECNT`, only printed | – | F, ? |
| `c0b8`, `c0bc` | `JPEG0_DCYBASE`, `JPEG0_DCUVBASE` | `JPDCYBASE`, `JPDCUVBASE` | – | F, ? |
| `c0c0` | `JPEG0_DMAOUTX32` | `JPDMAOUTX32`: source width << 16, bytes from line to line of the output | – | F, M |
| `c144` | `JPEG0_DCTIMER` | `DCTIMER`: a time limit? | – | F, ? |
| `c148` | `JPEG0_DEBLOCK` | `DEBLOCK`: `0x22105105` | – | F, ? |

## Compositor (`0xc800`–`0xc92c`)

[display.md](display.md). The display layers: it puts pictures together and hands the pixels to the screen controller.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `c800` | `COMP_CON` | **Control**: 0 on, 1 start | – | F, M |
| `c804`, `c808` | `COMP_04`, `COMP_08` | Written `f` and 0 | – | F, ? |
| `c80c` | `COMP_STA` | **State**: 0 done (cleared by writing 0), 9 looked at before a start | – | F, M |
| `c810` | `COMP_OSIZE` | (height − 1) << 16, width − 1 of what goes out | – | F, M |
| `c814` | `COMP_BG` | Background colour, 8 bits each | – | F |
| `c818` | `COMP_PARTS` | **Parts on**: 0 main picture, 1 and 2 overlays 0 and 1, 4 its place in `COMP_BGPOS` (`0xc860`), 7 scaler, 10:8 order of the pixels, 12 option, 13 conversion of `COMP_ADJ` (`0xc838`), 14 gamma tables, 18:15 output format, 19 with `COMP_64` (`0xc864`), 20 the matrix, 21–31 more. `0x52081` for a plain picture | – | F, M, ? |
| `c81c` | `COMP_1C` | Three numbers; `0x707`. With 0 no colours | – | F, ? |
| `c820` | `COMP_SIZE` | (height − 1) << 16, width − 1 of the main picture as it is read from memory, before the order turns it | – | F, M |
| `c824` | `COMP_POS` | Its place, y << 16, x | – | F |
| `c828`, `c830` | `COMP_YADR`, `COMP_UVADR` | Its brightness and colour planes, multiples of 32; the pixel read first, by the order | – | F, M |
| `c82c`, `c834` | `COMP_YSTRIDE`, `COMP_UVSTRIDE` | Their bytes from line to line, divided by 4 | – | F, M |
| `c838` | `COMP_ADJ` | Colour adjustment, four fields; `0x4000` for none | – | F, I |
| `c83c`, `c840`, `c844`, `c848` | `COMP_OV0SIZE`, `COMP_OV0POS`, `COMP_OV0ADR`, `COMP_OV0LEN` | **Overlay 0**: size, place, address, length | – | F |
| `c84c`, `c850`, `c854`, `c858` | `COMP_OV1SIZE`, `COMP_OV1POS`, `COMP_OV1ADR`, `COMP_OV1LEN` | **Overlay 1**: the same | – | F |
| `c85c` | `COMP_5C` | Options of the overlays | – | F, ? |
| `c860` | `COMP_BGPOS` | Place of the main picture on the background | – | F |
| `c864`, `c868` | `COMP_64`, `COMP_68` | With bit 19 of `COMP_PARTS` (`0xc818`) | – | F, ? |
| `c86c`, `c870`, `c874`, `c878` | `COMP_MAT0`, `COMP_MAT1`, `COMP_MAT2`, `COMP_MAT3` | A 3 by 3 matrix, with bit 20 of `COMP_PARTS` (`0xc818`) | – | F, I |
| `c87c` | `COMP_7C` | Only seen read | – | F, ? |
| `c880`–`c91c` | `COMP_COEF0`–`COMP_COEF39` | The scaler's 40 filter words | – | F, M |
| `c920`, `c924` | `COMP_XSCALE`, `COMP_YSCALE` | Ratios, x and y: source / target, `0x10000` for 1 | – | F, M |
| `c928`, `c92c` | `COMP_SCAISIZE`, `COMP_SCAOSIZE` | Size before and after the scaler, both turned with orders 4 and 5 | – | F, M |

## Run-length encoder at `0xd000`

Clock gate `CLK_GAT1` (`0x8844`) bit 1, reset `RST_CON0` (`0x8880`) bit 4, line 27. It packs runs of equal bytes, for the overlays (M). See [copy.md](copy.md).

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `d000` | `RLE_SADR` | Address of the first word of the source, or of the last to read it backwards | – | F |
| `d004` | `RLE_SLEN` | Words of the source | – | F |
| `d008` | `RLE_DADR` | Destination | – | F |
| `d00c` | `RLE_DCNT` | Words written, read at the end | – | F |
| `d010` | `RLE_DLEN` | Words the destination has room for | – | F |
| `d014` | `RLE_PND` | **State**: 0 and 1 done; written back to acknowledge | – | F |
| `d018` | `RLE_CON` | **Control**: 0 on, 1 start, 4 direction, 13:12 interrupts | – | F |

## Second USB controller (`0xd800`–`0xd850`)

[usb.md](usb.md), "The other controller". The ROM can use it in place of the first (`0x105c68`, line 29); the first controller's start touches a few.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `d800` | `USB1_00` | `f0` is written once `USB1_04` (`0xd804`) is ready | – | F, ? |
| `d804` | `USB1_04` | Written `1f`; bit 3 read as 1: ready | – | F, ? |
| `d808` | `USB1_08` | Written 0; the ROM also puts a number there (`0x1020c0`) | – | F, ? |
| `d80c` | `USB1_0C` | Bits 12:11 set | – | F, ? |
| `d810` | `USB1_10` | Command, with many values (`0x104fcc`…) | – | F, I, ? |
| `d818`, `d81c`, `d820` | `USB1_18`, `USB1_1C`, `USB1_20` | Written 0, `0x300`, `0x100` at the set-up | – | F, ? |
| `d834` | `USB1_34` | State or data, read after a command | – | F, ? |
| `d840` | `USB1_40` | Copy of a packet: 0 on, 2 direction (ROM `0x105028`) | – | F, I |
| `d844` | `USB1_44` | Bit 0 done | – | F, I |
| `d848`, `d84c` | `USB1_48`, `USB1_4C` | Two addresses | – | F, I |
| `d850` | `USB1_50` | Length less one; starts it | – | F, I |

## PSRAM controller (`0xf800`–`0xf8ac`)

[ram.md](ram.md) has the order and the values that start the chip. Written from code in on-chip RAM, never from code that runs in the PSRAM.

| Register | Name | What | Seen | Known |
|---|---|---|---|---|
| `f800` | `PSRAM_START` | 1, written last: starts the controller | – | F |
| `f804` | `PSRAM_04` | `0x80000001` for the 4 MiB chip | – | F, ? |
| `f810` | `PSRAM_10` | `000f0003` | – | F, ? |
| `f818` | `PSRAM_CAL` | Calibration before the set-up: bits 15, 23, 31 say "not yet", each for the 3-bit field below it (10:8, 18:16, 26:24), which is raised by one until they clear | – | F, I |
| `f81c` | `PSRAM_TIM` | Bits 8:1 and 18:11 two timing numbers from 0 to 255, bits 0 and 10 on. Not written by the start | – | F, I |
| `f820`, `f828`, `f82c`, `f830`, `f834`, `f838`, `f83c` | `PSRAM_20`, `PSRAM_28`, `PSRAM_2C`, `PSRAM_30`, `PSRAM_34`, `PSRAM_38`, `PSRAM_3C` | Set-up values ([ram.md](ram.md#the-controller)); `f820` is written only for other kinds of chip | – | F, ? |
| `f840`, `f844`, `f848` | `PSRAM_ID0`, `PSRAM_ID1`, `PSRAM_ID2` | What the chip says of itself after the start: bits 4:0 of `f844` = `0d`, bits 4:3 of `f848` = 1 for 4 MiB, 2 for 8 MiB | – | F, I |
| `f858`, `f85c` | `PSRAM_58`, `PSRAM_5C` | `0008000b`, `0103000c` | – | F, ? |
| `f860` | `PSRAM_STA` | Reads 3 when the start is done | – | F |
| `f864`, `f868`, `f86c`, `f870`, `f874`, `f878`, `f87c`, `f880`, `f884`, `f888`, `f88c`, `f890`, `f894` | `PSRAM_64`, `PSRAM_68`, `PSRAM_6C`, `PSRAM_70`, `PSRAM_74`, `PSRAM_78`, `PSRAM_7C`, `PSRAM_80`, `PSRAM_84`, `PSRAM_88`, `PSRAM_8C`, `PSRAM_90`, `PSRAM_94` | Set-up values ([ram.md](ram.md#the-controller)); `f888` and `f88c` are written only for other kinds of chip | – | F, ? |
| `f898` | `PSRAM_TIMSTA` | 7:0 and 15:8 the two timing numbers in force | – | F, I |
| `f8a4` | `PSRAM_A4` | 0 | – | F, ? |
| `f8ac` | `PSRAM_AC` | Bits 14:13 cleared at the end of the start | – | F, ? |

**Sources.** [Who uses each register and where: the BootROM, the cameras' original firmware, this project's programs](../../../re/reference-sources.md#registers).
