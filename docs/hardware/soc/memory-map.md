# Memory map

One address space of 32 bits for code and data. **The peripherals' registers are not in it**: they are special registers, a space of 65,536 numbers of its own ([below](#registers)).

| Addresses | Size | What | Known |
|---|---|---|---|
| above `0x02400000` | | nothing known. A load from `0x7ffffff0` stops the CPU for good. A PSRAM of 8 MiB would reach `0x027fffff` ([ram.md](ram.md)) | M, F |
| `0x02000000`–`0x023fffff` | 4 MiB | **RAM**, a chip of its own, [to be started](ram.md). Cached | M |
| `0x00100000`–`0x001069ff` | 26.5 KiB | **BootROM**. Zeros from there to `0x0010ffff`. Its first KiB runs but reads as zeros; the DMA copy channels cannot read the ROM at all | M |
| `0x00066000`–`0x00066cff` | | tables of the JPEG peripheral: encoder `0x66000`, `0x66800`, decoder `0x66400` | M |
| `0x00064000`–`0x000648ff` | | tables of the second JPEG peripheral | F |
| `0x00050800`–`0x00050dff` | 3 x 512 | gamma tables of the compositor (display layers) | F |
| `0x00050000`–`0x000507ff` | 2 x 1024 | palettes of the two overlays, 256 words each: overlay 0 at `0x50000`, overlay 1 at `0x50400` ([display.md](display.md)) | M |
| `0x00008000`–`0x00008fff` | 4 KiB | packets of the USB controller. `0x9000` to `0x9fff` reads 0 | M |
| `0x00000000`–`0x00004fff` | 20 KiB | **on-chip RAM** (SRAM), as fast as the cache, works without the PSRAM | M |

The on-chip RAM ends at `0x4fff`: `0x5000` does not hold what is written, and no KB from `0x2000` repeats a lower one (M). Nothing above `0x4fff` is known to be used but the areas in the table.

## On-chip RAM

| Addresses | Used by | For | Known |
|---|---|---|---|
| `0x4f74`–`0x4fff` | BootROM | its variables: from the header read `0x4f74`, the header's sector `0x4f84`, sources `0x4fcc`, factory words (probably eFuse) `0x4fa4`–`0x4faf` | F M |
| below `0x4f6c` | BootROM | its stack | F |
| `0x4a00`–`0x4bff` | BootROM | the sector it looks for a header in | F |
| `0x4c00`–`0x4dff` | BootROM | sectors still to look at, while it searches a card | F |
| `0x4800`–`0x49ff` | BootROM | sectors whose partitions it took | F |
| `0x4440`… | BootROM | a packet, with the second USB controller | F |
| `0x2000`–`0x200f` | SD card controller | the card's long replies, wherever the program points it; the ROM uses `0x4ff0` | M |
| `0x0000`–`0x00ff` | whoever runs | exception vectors, 16 bytes each, if the vector base is 0 | M |

Everything else is the program's. Once the ROM is done (the program does not return to it and does not use the loader), all of it is. It is as fast as the cache: the place for code that runs often
and for code that must run while the PSRAM does not answer (M: code copied to `0x3500`–`0x4cff` runs there).

## The PSRAM

`0x02000000`–`0x023fffff`, all of it the program's: the hardware keeps nothing there. The chip has to be started through its controller before the first access ([ram.md](ram.md)), and loses its contents
at power-off. **While the CPU's clock is changed the PSRAM does not answer**: the code that does it must be in the cache or on chip ([clocks-power.md](clocks-power.md#pll1-the-cpus-clock)).

## Alignment

Words on multiples of 4, half words on multiples of 2. **Anything else is skipped silently** (M). Peripherals ask for more:

| Peripheral | Buffers aligned to |
|---|---|
| anything with DMA | 16 bytes, a cache line, and a whole number of them |
| compositor, JPEG, sensor input, loudspeaker | 32 bytes (M: works; less was not tried) |
| rotation engine | 64 the source, 32 the destination |

The least that would work was not tried.

## Registers

`l.mfspr rD,rA,K` reads special register rA | K, `l.mtspr rA,rB,K` writes rB to it. The number goes up in steps of 4 for the chip's own peripherals, by 1 for the CPU's.

```
l.ori   r3, r0, 0x8800
l.mfspr r4, r3, 0x40       # clock gates, CLK_GAT0
l.mtspr r0, r5, WDT_CON    # or the whole number in the instruction, with r0
```

| Numbers | Peripheral | Page |
|---|---|---|
| `f800`–`f8ac` | PSRAM | [ram.md](ram.md) |
| `d800`–`d850` | second USB controller | [usb.md](usb.md) |
| `d000`–`d018` | run-length encoder | [copy.md](copy.md) |
| `c800`–`c92c` | compositor | [display.md](display.md) |
| `c000`–`c148` | JPEG | [jpeg.md](jpeg.md) |
| `b800`–`b954` | second JPEG peripheral | [jpeg.md](jpeg.md) |
| `b000`–`b1e8` | sensor input (camera interface) | [capture.md](capture.md) |
| `a800`–`a86c` | screen controller | [display.md](display.md) |
| `a000`–`a180` | USB controller | [usb.md](usb.md) |
| `9940`–`9948` | factory words | [clocks-power.md](clocks-power.md) |
| `9900`–`9908` | free-running counter | [timers.md](timers.md) |
| `98c0`–`98cc` | set-up of a RAM chip of another kind | [bootrom.md](bootrom.md#clocks-power-ram-chips) |
| `9880`–`989c` | SD card | [sd.md](sd.md) |
| `9840`–`9870` | USB transceiver and packets | [usb.md](usb.md) |
| `9800`–`983c`, `98a8`–`98b4` | timers | [timers.md](timers.md) |
| `9280`–`92e0` | order of access to the RAM (bus arbitration) | [registers.md](registers.md) |
| `9244`–`927c`, `9000`–`900c` | flash SPI | [spi-flash.md](spi-flash.md) |
| `9170`–`9178` | ADC | [adc.md](adc.md) |
| `9100`–`9160` | sound | [audio.md](audio.md) |
| `9080`–`90e0` | UART, I2C | [uart.md](uart.md), [i2c.md](i2c.md) |
| `9010`–`903c` | second SPI, parallel output | [copy.md](copy.md) |
| `898c`–`89a8` | rotation engine | [copy.md](copy.md) |
| `8900`–`892c` | DMA copy channels | [copy.md](copy.md) |
| `88e0`–`88ec` | bus to the PMIC | [../camera/power.md](../camera/power.md) |
| `8800`–`88dc` | clocks, supplies, resets, watchdog | [clocks-power.md](clocks-power.md) |
| `8000`–`83cc` | pins (GPIO, pin mux) | [gpio.md](gpio.md) |
| `4800`–`4814` | interrupts | [interrupts.md](interrupts.md) |
| `0000`–`2008` | CPU | [cpu.md](cpu.md) |

**Not every number without a register faults.** A read of register 1 or of register 3 gives `0x65803200`, and the CPU takes vector `0x20` at the next instruction (M); registers 0 and 2 read the same number, so probably do the same (I). `0x0300`, `0x0400`, `0x1c00` and `0x1d00`, where no register is known either, were read with no exception, `0x0400` and `0x1c00` as 0 (M). What decides between the two is not known. A write to a number without a register does nothing (M). A write
with one bit changed is read, change, write: there are no set or clear registers, so code that shares a register with an interrupt handler must keep it out.

**Sources.** [The USB controller's memory on another camera](https://github.com/matu6968/appotech-sdk/blob/9d2445caa5373ccbdcdfd69f813b705e9a3f2b78/research/usb-musb.md), by [matu6968](https://github.com/matu6968/appotech-sdk); [Measurements of the memories](../../../re/cpu.md); [the registers that do not exist](../../../re/bootrom-hidden.md); [the dumps](../../../dumps/README.md).
