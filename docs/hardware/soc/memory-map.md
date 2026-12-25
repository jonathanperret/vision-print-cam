# Memory map

One address space of 32 bits for code and data. **The blocks' registers are not in it**: they are special registers, a space of 65,536 numbers of its own ([below](#registers)).

| Addresses | Size | What | Known |
|---|---|---|---|
| above `0x02400000` | | nothing known. A load from `0x7ffffff0` stops the CPU for good. The bootstrap has a branch for a chip of 8 MiB, up to `0x027fffff` | M, F |
| `0x02000000`–`0x023fffff` | 4 MiB | **RAM**, a chip of its own. Cached | M |
| `0x00100000`–`0x001069ff` | 26.5 KiB | **BootROM**. Zeros from there to `0x0010ffff` in the [dump](../../../dumps/README.md). Its first KiB runs but reads as zeros; the copy channels cannot read the ROM at all | M |
| `0x00066000`–`0x00066cff` | | tables of the JPEG block: encoder `0x66000`, `0x66800`, decoder `0x66400` | M |
| `0x00064000`–`0x000648ff` | | tables of the second JPEG block | F |
| `0x00050800`–`0x00050dff` | 3 x 512 | gamma tables of the compositor | F |
| `0x000507de`… | | palettes of the overlays, probably | F I |
| `0x00008000`–`0x00008fff` | 4 KiB | packets of the USB controller. `0x9000` and above reads 0 | O |
| `0x00000000`–`0x00004fff` | 20 KiB | **on-chip RAM**, as fast as the cache, works without the RAM chip | M |

The on-chip RAM ends at `0x4fff`: `0x5000` does not hold what is written, and no KB from `0x2000` repeats a lower one (camera, `re/cpu.md`). Nothing above `0x4fff` is known to be used but the areas in the table. A program in RAM may ignore it, but for the vectors.

## On-chip RAM

| Addresses | Used by | For | Known |
|---|---|---|---|
| `0x4f74`–`0x4fff` | BootROM | its variables: from the header read `0x4f74`, sources `0x4fcc`, factory words `0x4fa4`–`0x4faf` | F M |
| below `0x4f6c` | BootROM | its stack | F |
| `0x4a00`–`0x4bff` | BootROM | the sector it looks for a header in | F |
| `0x3500`–`0x4cff` | Sunday Drive, Windup Post | code of theirs that runs often (`apx::load_internal_code!`); taking a picture and printing leave it as it is | M |
| `0x3400`–`0x34bf` | our programs | report of the last crash | M |
| `0x2000`–`0x200f` | SD card controller | the card's long replies | M |
| `0x1fec` | bootstrap | calibration of the battery's reference | M |
| `0x1e6c`–`0x1f6b` | bootstrap | the ROM's stack page, to go back to the ROM | F |
| `0x0100`–`0x1fff` | bootstrap | its code and variables | F |
| `0x0000`–`0x00ff` | whoever runs | exception vectors, 16 bytes each | M |

After the stock firmware or in the loader the bootstrap is still there: the first KiB was read through the loader and equals the flash from `0x200` on (M).

## The RAM chip

| Addresses | Stock firmware | Our programs |
|---|---|---|
| top | `0x023ffffc` bootstrap's stack, `0x023fec00` stock heap's end | `0x023f9000`–`0x023fffff` the launcher's kernel |
| | | `0x023e9000`–`0x023f8fff` stack, 64 KiB |
| | heap from `0x02094340` | heap |
| bottom | `0x02000000` code, 994 sectors of 512 bytes, then variables | `0x02000000` program, constants, variables |

(F for the stock firmware, [apx.ld](../../../rust-sdk/apx/apx.ld) for ours.) The chip loses its contents at power-off. Everything a program may use without asking is the 4 MiB, less the kernel if it wants to return to the launcher.

The bootstrap starts the chip and finds its timing by trial (registers `0xf800`…, `PSRM:` in the log); after a start over USB from the stock firmware that is done. **While the CPU's clock is changed the RAM
chip does not answer**: the code that does it must be in the cache or on chip ([clocks-power.md](clocks-power.md)).

## Alignment

Words on multiples of 4, half words on multiples of 2. **Anything else is skipped silently** (M). Blocks ask for more:

| Block | Buffers aligned to |
|---|---|
| anything with DMA | 16 bytes, a cache line, and a whole number of them |
| compositor, JPEG, sensor input, loudspeaker | 32 bytes, as our drivers and the stock firmware do |
| rotation engine | 64 the source, 32 the destination |

The least that would work was not tried.

## Registers

`l.mfspr rD,rA,K` reads special register rA | K, `l.mtspr rA,rB,K` writes rB to it. The number goes up in steps of 4 for the chip's own blocks, by 1 for the CPU's.

```
l.ori   r3, r0, 0x8800
l.mfspr r4, r3, 0x40       # clock gates, 0x8840
l.mtspr r0, r5, 0x880c     # or the whole number in the instruction, with r0
```

In Rust, `jt5295::spr::{read, write, set, clear, update}` ([spr.rs](../../../rust-sdk/jt5295/src/spr.rs)). From the computer, a running program's registers can be read through `apxd.py` (`re/bootrom-hidden/hand.py` shows how).

| Numbers | Block | Page |
|---|---|---|
| `f800`–`f8ac` | RAM chip | [registers.md](registers.md) |
| `d800`–`d850` | second USB controller | [usb.md](usb.md) |
| `d000`–`d018` | a block that packs data | [copy.md](copy.md) |
| `c800`–`c92c` | compositor | [display.md](display.md) |
| `c000`–`c148` | JPEG | [jpeg.md](jpeg.md) |
| `b800`–`b954` | second JPEG block | [jpeg.md](jpeg.md) |
| `b000`–`b1e8` | sensor input | [capture.md](capture.md) |
| `a800`–`a86c` | screen controller | [display.md](display.md) |
| `a000`–`a180` | USB controller | [usb.md](usb.md) |
| `9940`–`9948` | factory words | [clocks-power.md](clocks-power.md) |
| `9900`–`9908` | free counter | [timers.md](timers.md) |
| `98c0`–`98cc` | set-up of a RAM chip | [boot.md](boot.md) |
| `9880`–`989c` | SD card | [sd.md](sd.md) |
| `9840`–`9870` | USB transceiver and packets | [usb.md](usb.md) |
| `9800`–`983c`, `98a8`–`98b4` | timers | [timers.md](timers.md) |
| `9280`–`92e0` | order of access to the RAM | [registers.md](registers.md) |
| `9244`–`927c`, `9000`–`900c` | flash SPI | [spi-flash.md](spi-flash.md) |
| `9170`–`9178` | ADC | [adc.md](adc.md) |
| `9100`–`9160` | sound | [audio.md](audio.md) |
| `9080`–`90e0` | UART, I2C | [uart.md](uart.md), [i2c.md](i2c.md) |
| `9010`–`903c` | second SPI, parallel output | [copy.md](copy.md) |
| `898c`–`89a8` | rotation engine | [copy.md](copy.md) |
| `8900`–`892c` | copy channels | [copy.md](copy.md) |
| `88e0`–`88ec` | bus to the power chip | [../camera/power.md](../camera/power.md) |
| `8800`–`88dc` | clocks, supplies, resets, watchdog | [clocks-power.md](clocks-power.md) |
| `8000`–`83cc` | pins | [gpio.md](gpio.md) |
| `4800`–`4814` | interrupts | [interrupts.md](interrupts.md) |
| `0000`–`2008` | CPU | [cpu.md](cpu.md) |

What a register returns that does not exist: `65803200`, then the CPU takes vector `0x20` at the next instruction. A write there does nothing (M, [bootrom-hidden.md](../../../re/bootrom-hidden.md)). A write
with one bit changed is read, change, write: there are no set or clear registers, so code that shares a register with an interrupt handler must keep it out.
