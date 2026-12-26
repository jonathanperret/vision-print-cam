# Every register

All the special registers (SPRs) that the BootROM, the stock firmware or our own programs are seen to read or write, in the order of their numbers.
A register is read with `l.mfspr` and written with `l.mtspr`; how to do it in Rust or in assembly: [memory-map.md](memory-map.md), "Registers".
The letters of the evidence are those of [../README.md](../README.md).

**Reading the table**

- *Register*: hexadecimal, without `0x`. Several in one row have the same meaning for several units. `a`–`b`: every fourth number from a to b.
- *What*: bits are numbered from 0, the lowest; `14:10` is a field from bit 14 down to bit 10. Values are hexadecimal unless a unit says otherwise.
- *Seen*: a value read on the camera, not a reset value: **no register was ever read right after power-on**, before the BootROM runs.
- *Used by*: R the BootROM, B the bootstrap in the flash, S the stock application, P our programs; `r` it reads, `w` it writes. A register nobody reads may be
  write-only, or not: that was tested for a few only.
- *Known*: the evidence. **`?` means that the role, or an important part of it, is unknown.** The link is the note or the driver with the details; without a
  link, `python3 docs/hardware/check_registers.py where NUMBER` gives the places in the firmware's code.

A number that is not here is not known to exist. Reading one that does not exist gives `65803200`, then vector `0x20` at the next instruction; writing one does
nothing (M, [bootrom-hidden.md](../../../re/bootrom-hidden.md)).

## CPU, caches, storage (`0x0000`–`0x3fff`)

These are the CPU's own registers, in groups of `0x800`. Details: [cpu.md](cpu.md). In the public OpenRISC manual group 0 is the system group, 3 the data cache, 4 the instruction cache, 5 the multiply-accumulate unit, 9 the interrupt controller. The groups fit here, most of the numbers inside a group do not.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `0000`, `0001`, `0002` | In the manual: version, units present, CPU configuration. The same number in all three, so not to be decoded | `65803200` | – | M, G · [interrupts.md](../../../re/interrupts.md) |
| `0005`, `0006` | In the manual: cache configuration | 0 | – | M, G · [interrupts.md](../../../re/interrupts.md) |
| `0011` | In the manual: the status register. **Not here**: see `0x0018` | 0 | – | M · [interrupts.md](../../../re/interrupts.md) |
| `0018` | **Status register**. Bit 1 lets vector `0x50` in, bit 2 vector `0x80`; 9 compare flag, 10 carry, 11 overflow; 14 the vector base of `0x0050` counts (0: the BootROM's vectors) | `00008082` in a program started by the loader; bits 7 and 15 unknown | R rw, B rw, S rw, P rw | M · [interrupts.md](../../../re/interrupts.md), [cpu.md](../../../re/cpu.md) |
| `0020` | In the manual the return address. Reads 0 here in an interrupt; saved and restored all the same by the ROM's and the stock firmware's stubs | 0 | R rw, B rw, P r | M · [interrupts.md](../../../re/interrupts.md) |
| `0030` | In the manual the faulting address. Our crash report reads it; what it holds here is unknown | – | P r | ? · [exception.rs](../../../rust-sdk/jt5295/src/exception.rs) |
| `0040` | **Return address** of an interrupt or exception; `l.rfe` jumps to it | `00100010` after an `l.rfe` | R rw, B rw, P r | M · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `0050` | **Vector base**, counts when bit 14 of `0x0018` is set. The stock bootstrap writes 0 | – | B w | M, F · [interrupts.md](../../../re/interrupts.md) |
| `0400`–`043f` | In the manual: copies of the CPU's registers. Not here | 0 | – | M · [interrupts.md](../../../re/interrupts.md) |
| `1800` | **Data cache control**: bit 0 on | – | S rw, P rw | F · [cpu.md](../../../re/cpu.md) |
| `1804` | Data cache range operation; its stock routine `0x020274c0` is called by nothing. Probably: drop without writing back | – | S w | F, I · [cpu.md](../../../re/cpu.md) |
| `1808` | Written with `02000000` before the data cache is switched on (`0x0202733c`). Probably empties it or gives the start of the cached memory | – | S w, P w | F, ? · [cpu.md](../../../re/cpu.md) |
| `180c` | Address of a range to **write back**; starts the operation | – | S w, P w | F, I · [cache.rs](../../../rust-sdk/jt5295/src/cache.rs) |
| `1810` | Data cache range operation, once at the stock start (`0x0202758c`). Unknown | – | S w | F, ? · [cpu.md](../../../re/cpu.md) |
| `1814` | Address of a range to **write back and drop**; starts the operation | – | S w, P w | F, I · [cpu.md](../../../re/cpu.md) |
| `181c` | Lines of 16 bytes in the range, less one; at most 255. Written before each of the others | – | S w, P w | F · [cache.rs](../../../rust-sdk/jt5295/src/cache.rs) |
| `2000` | **Instruction cache control**: bit 0 on. Off and on alone keeps the old code | – | S rw, P rw | M · [cpu.md](../../../re/cpu.md) |
| `2008` | 0 written while the cache is off **empties the instruction cache** | – | S w, P w | M · [cpu.md](../../../re/cpu.md) |
| `2800` | Written by the ROM with bits 2 and 3 of `0x2804` (`0x103d68`), then read back. In the manual this group belongs to the multiply-accumulate unit; the ROM may only use it as a place to keep a number | – | R rw | F, ? · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `2804` | The same: the ROM keeps here what it sampled from PA3 and PE10 (`0x103d54`), after a copy of `0x8808` | – | R rw | F, ? · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |

## Interrupt controller (`0x4800`–`0x4814`)

[interrupts.md](interrupts.md). The numbers of the lines are there.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `4800` | **Enable**: bit n lets line n through (stock `0x02027104`) | `00808000` in the USB loader | R rw, S rw, P rw | M · [interrupts.md](../../../re/interrupts.md) |
| `4804` | **Vector**: bit n = 0 sends line n to vector `0x50`, 1 to `0x80` (`0x0202714c`) | 0 | S rw | M · [interrupts.md](../../../re/interrupts.md) |
| `480c` | **Pending**, read only as far as used: bits 0–4 the line for vector `0x50`, 16–20 for `0x80`; 24 a handler of `0x50` runs, 25 one of `0x80`, 26 one of `0x80` that interrupted `0x50` | `0000000f` with USB pending; 0 with nothing | S r | M · [interrupts.md](../../../re/interrupts.md) |
| `4814` | The stock set-up sets bit 1 (`0x020272c4`). Unknown | – | S rw | F, ? |

## Pins (`0x8000`–`0x8388`)

[gpio.md](gpio.md). One register for each bank, 4 apart: +0 A, +4 B, +8 C, +c D, +10 E; bit n is pin n of the bank.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `8000`, `8004`, `8008`, `800c`, `8010` | **Level**: read the pin, write the output (stock `0x020283dc`, `0x020284e4`) | – | R rw, B rw, S rw, P rw | M, F · [gpio.md](../../../re/soc/gpio.md) |
| `8040`, `8044`, `8048`, `804c`, `8050` | **Direction**: 1 input, 0 output (`0x020281dc`) | – | R rw, B rw, S rw, P rw | M, F · [gpio.md](../../../re/soc/gpio.md) |
| `8080`, `8084`, `8088`, `808c`, `8090` | **Pull-up**: 1 on (`0x02028280`) | – | R rw, S rw, P rw | F · [gpio.md](../../../re/soc/gpio.md) |
| `80c0`, `80c4`, `80c8`, `80cc`, `80d0` | **Pull-down**: 1 on (`0x02028280`) | – | S rw, P rw | F · [gpio.md](../../../re/soc/gpio.md) |
| `8100`, `8104`, `8108`, `810c`, `8110` | Set for a pin that a peripheral drives, cleared for a pin the program drives (`0x02028568`) | – | R rw, B rw, S rw, P rw | F, ? · [gpio.md](../../../re/soc/gpio.md) |
| `8140`, `8144`, `8148`, `814c`, `8150` | Cleared for a pin the program drives (`0x0202834c`). Unknown | – | S rw, P rw | F, ? |
| `8180`, `8184`, `8188`, `818c`, `8190` | Written by a stock routine that nothing calls (`0x02028684`). Unknown | – | S rw | F, ? |
| `81c0`, `81c4`, `81c8`, `81cc`, `81d0` | Cleared for a pin the program drives (`0x02028718`). In our driver: the pin is held high | – | S rw, P rw | F, I · [gpio.rs](../../../rust-sdk/jt5295/src/gpio.rs) |
| `8200`, `8204`, `8208`, `820c`, `8210` | The same, held low | – | S rw, P rw | F, I · [gpio.rs](../../../rust-sdk/jt5295/src/gpio.rs) |
| `8280`, `8288` | The bootstrap sets bits 14–26 and 0–12 of `0x8288` and 14–26 of `0x8280`, one by one, before it tries the RAM chip (`0x0920`): probably the 13 lines to that chip | – | B rw | F, ? |
| `8340` | **Route of selectors 0–3**: 19:15 selector 0, 14:10 selector 1, 9:5 UART output (6 = PA7, 0 = none), 4:0 UART input (table `0x0206a26c`) | – | B rw, S rw, P rw | F · [gpio.md](../../../re/soc/gpio.md) |
| `8344` | **Route of selectors 4–11**: 24:22, 21:20 flash (1 = PA8, 10, 11; 2 = with PA9), 19:17, 16 SD card, 15:12 timer 3's output, 11:8 timer 2's, 7:4 timer 1's, 3:0 timer 0's. The second SPI writes 15:14 = 2 | – | R rw, S rw, P rw | F · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `8348` | **Route of selectors 12–18**: 20, 19:17, 16:14 parallel output, 11:10 sensor clock (2 = PD10), 9:6 screen (13), 5:3 second I2C, 2:0 I2C (3 = PD13, PD15) | `00000b43` in the USB loader after the stock firmware | S rw, P rw | F, M · [notes.md](../../../re/sensor/notes.md) |
| `834c`, `8350` | Bits set by `0x020287e4`, called once (`0x020332c4`). Unknown | – | S rw | F, ? |
| `8380`, `8384`, `8388`, `838c`, `8390` | **Use as a pin**: set when the pin is configured, by the program or for the screen, the card and I2C (`0x020285f8`) | – | S rw, P rw | F · [gpio.rs](../../../rust-sdk/jt5295/src/gpio.rs) |
| `83c0` | **Pin interrupts**, enable by bit; handlers at RAM `0x02081284`, line 7 | – | S rw | F |
| `83c4`, `83c8` | Pin interrupts, kind of event: four modes set by `0x020288d4`; which is which is not worked out | – | S rw | F, ? |
| `83cc` | Pin interrupts: pending in bits 0–15; writing 1 << (n + 16) acknowledges (`0x02028a04`) | – | S rw | F |

## Clocks, supplies, reset, watchdog (`0x8804`–`0x88ec`)

[clocks-power.md](clocks-power.md), and [../camera/power.md](../camera/power.md) for the power chip behind `0x88e0`.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `8804` | Data of the loader on a clocked port: the ROM reads it eight times for each word (`0x1033f4`) | – | R r | F, I · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `8808` | Bit 0, with bit 15 of `0x8878`, makes the ROM sample the pins that choose a loader (`0x103ce0`) | 0 | R r | M, F · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `880c` | **Watchdog**: `5500` stops it; `0005000n` feeds it with time n (0–7); `39` resets the chip. Bit 4 read as 1: it runs. The ROM feeds it with `5001d`, the stock firmware with `50006` | `0000001d` whatever is written | R rw, B w, S rw, P w | M, F · [bootrom-hidden.md](../../../re/bootrom-hidden.md), [watchdog-power.md](../../../re/soc/watchdog-power.md) |
| `8814` | Four units of 1 to 3 bits (stock `0x02028a9c`, `0x02028c70`, `0x02028d1c`; no caller). Unknown | – | S rw | F, ? |
| `8838` | Set up by the ROM for a RAM chip (`0x103eb4`): bits 4, 5, 8, 11, 14–17, 18, 19 in steps with waits, 22:15 a value tried out one after the other. Read back bit 0. Probably a delay line | – | R rw | F, I |
| `8840` | **Clock gates 0–31**, 1 = clock off: 7 compositor, 10–13 timers 0–3, 17 power chip's bus, 20 flash SPI, 21 second SPI and parallel output, 22 SD card, 24 and 30 sound, 25 screen, 26 second JPEG block, 27 sensor input, 29 ADC, 31 JPEG block. The rest unknown (`0x02027730`) | – | B rw, S rw, P rw | F · [cold.rs](../../../rust-sdk/jt5295/src/cold.rs) |
| `8844` | **Clock gates 32–**: bit 0 USB, 1 the block at `0xd000`, 2 rotation engine, 3 flash clock | – | R rw, S rw, P rw | F |
| `8848` | **Clock selection**: 1:0 the CPU's (clearing both on PLL1 freezes the camera), 5 cleared for the sensor clock, 9:8 cleared for sound, 16:14 = 5 for USB, 24 set for the 32 kHz oscillator, 26 sensor input option | `01000003` | R rw, B rw, S rw, P rw | M, F · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `884c` | **Clock dividers**: 7:0 system, 12:8 sensor clock (288 MHz / (n + 1)), 27:24 = `b` for sound, 31 set for USB | `80000001` | R rw, B rw, S rw, P rw | M, F · [notes.md](../../../re/sensor/notes.md) |
| `8850` | **Clock dividers and resets**: 1:0 with the CPU's clock, 16 USB transceiver reset, 25:24 and 27 USB, 26 sensor clock restart, 31:28 = 3 flash | `13000001` | R rw, S rw, P rw | M, F · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `8854` | `80000000` + n << 26, a sensor input option (`0x0202f780`); called at `0x0203a5f4` | – | S rw | F, ? |
| `8858` | **PLL1 control**: `1623` with `0b71b000` for 96 MHz, `1123` with `112a8800` for 144 MHz, `1163` with `04650000` in the bootstrap's other branch | `1123` | R rw, B w, P rw | M, F · [interrupts.md](../../../re/interrupts.md) |
| `885c` | **PLL1 rate**, see above | `112a8800` | R rw, B w, P rw | M, F · [interrupts.md](../../../re/interrupts.md) |
| `8860`, `8864` | **PLL2** control and rate: the bootstrap writes `1623` and `0bebc200` | – | B w | F · [clock.md](../../../re/soc/clock.md) |
| `8868` | **Analog supplies**: 4:0 voltage and 5 on, selector 0 (the sensors'); 11:7 voltage and 12 on, selector 1; 14:13 = 2; 15 the ADC's reference; 20:16 trim from the factory word; 28 set by the ROM | – | R rw, B rw, S rw, P rw | F, M · [cold-start.md](../../../re/cold-start.md) |
| `886c` | **Analog supplies** of the screen's reset (bit 10) and of sound (4:0, 9, 13:11, 22:19, 24, 31:30); 29:27 with selector 2 | – | S rw, P rw | F, ? · [notes.md](../../../re/sensor/notes.md) |
| `8870` | **Sound's analog stage**, switched on in steps (`0x0202bfd4`): bits 0, 1, 2, 5, 8, 9 | – | S rw, P rw | F, ? · [mod.rs](../../../rust-sdk/jt5295/src/audio/mod.rs) |
| `8874` | 7:0 the loudspeaker's amplifier (`bb` on, 0 off), 8 pulls the screen's reset low, 9 set with sound | – | S rw, P rw | F, M · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `8878` | Bit 15: the ROM samples the pins that choose a loader, then clears it. Bit 13 set by the ROM before a change of clock (`0x1044c8`). The rest unknown | `00007fff` | R rw | M, F, ? · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `887c` | **Screen bus divider**: (n − 1) << 2; stock n = 11 | – | S w, P w | F · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `8880` | **Resets**, 0 = held in reset: bit 1 second JPEG block, 2 JPEG block, 3 rotation engine, 4 the block at `0xd000` (`0x0202778c`) | – | S rw, P rw | F |
| `8884` | Bit 0 cleared then set by the bootstrap before it tries the RAM chip (`0x15fc`): probably its controller's reset | – | B rw | F, I |
| `88dc` | The bootstrap writes `60`. Unknown | – | B w | F, ? |
| `88e0` | **Power chip bus, control**: 0 a second has passed, 1 the alarm has come, 3 busy, 6 on, 8 select, 9 interrupt each second, 10 interrupt at the alarm, 21 external power is there; 2 unknown | – | R rw, B rw, S rw, P rw | F, M · [pm.rs](../../../rust-sdk/jt5295/src/pm.rs) |
| `88e4` | Power chip bus, acknowledge: 1 written clears bit 0, 1 or 2 of `0x88e0` (`0x0202aa48`) | – | S rw, P w | F · [cold.rs](../../../rust-sdk/jt5295/src/cold.rs) |
| `88ec` | Power chip bus, **data**: writing sends a byte, then it holds the byte received | – | R rw, B rw, S rw, P rw | F, M · [pm.rs](../../../rust-sdk/jt5295/src/pm.rs) |

## Memory copy (`0x8900`–`0x892c`)

[copy.md](copy.md). Three channels of the same layout.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `8900`, `8910`, `8920` | **Control**: 0 on, 1 done, 3 written 1 acknowledges | – | R rw, S rw | F, M · [cpu.md](../../../re/cpu.md) |
| `8904`, `8914`, `8924` | Source address | – | R w, S w | F, M · [cpu.md](../../../re/cpu.md) |
| `8908`, `8918`, `8928` | Destination address | – | R w, S w | F, M · [cpu.md](../../../re/cpu.md) |
| `890c`, `891c`, `892c` | Length in bytes less one; **starts the copy** | – | R w, S w | F, M · [cpu.md](../../../re/cpu.md) |

## Time stamp block and rotation engine (`0x8980`–`0x89a8`)

[copy.md](copy.md), "Rotation engine". `0x8980` to `0x8988` are used beside the sensor input and get screen or picture coordinates; what they do is not worked out.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `8980` | Bit 0 on, 1 and 2 options (`0x0202d834`, `0x0202d8b0`) | – | S rw | F, ? |
| `8984` | Two coordinates: y (even) << 16, x (multiple of 4) | – | S w | F, ? |
| `8988` | Two coordinates, or 0 | – | S w | F, ? |
| `898c` | **Rotation engine, control**: 0 on, 1 one plane of bytes only, 2 interrupt, 31 start (`0x0202dc5c`…) | – | S rw, P rw | F, M · [chip.rs](../../../rust-sdk/compositor/src/chip.rs) |
| `8990`, `8994` | Source: brightness plane, colour plane; multiples of 64 | – | S rw | F |
| `8998`, `899c` | Destination: the same; multiples of 32 | – | S w | F |
| `89a0` | (height − 1) << 16, width − 1 | – | S w | F |
| `89a4` | Bytes from line to line, divided by 4, of both sides | – | S w | F |
| `89a8` | Bit 0 done; written back to acknowledge. Line 23 | – | S rw | F |

## Flash SPI (`0x9000`–`0x900c`)

[spi-flash.md](spi-flash.md). Goes on at `0x9244`.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9000` | **Control**: 0 on, 1 DMA, 5 the key counts, 7 receive, 14 deselect the chip. Set up with `01115005` | `01115084` | R rw, S rw, P rw | M, F · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `9004`, `9008` | Written 0. The ROM also reads `0x9008`. Unknown | – | R rw, S w | F, ? · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `900c` | **DMA mode**: 0, 2 and 7 set for a reading (`85`), `05` for a writing; 19:18 cleared at the end | – | R rw, S rw, P rw | F · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |

## Second SPI and parallel output (`0x9010`–`0x903c`)

[copy.md](copy.md), "Second SPI" and "Parallel output". The ROM's loaders 7 and 8 use the SPI; the stock firmware has routines for both and calls none.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9010` | Second SPI, **control**: 0 on, 5 receive, 7 done; 2 and 4 mode | – | R rw, S rw | F · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `9014` | Second SPI, data | – | R rw, S rw | F |
| `9018` | Second SPI, divider: clock / (2 f) − 1 | – | R w, S w | F |
| `901c` | Second SPI, words of DMA less one; starts it | – | R w, S w | F |
| `9020` | Second SPI, address of DMA | – | R w, S w | F |
| `9024` | Parallel output, control | – | S rw | F |
| `9028` | Parallel output, value | – | S rw | F |
| `902c` | Parallel output, divider | – | S w | F |
| `9030` | Parallel output, bit 0 done and its acknowledge. Line 26 | – | S rw | F |
| `9034` | Parallel output, what was read | – | S r | F |
| `9038` | Parallel output, words of DMA; starts it | – | S w | F |
| `903c` | Parallel output, address of DMA | – | S w | F |

## UART and I2C (`0x9080`–`0x90e0`)

[uart.md](uart.md), [i2c.md](i2c.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9080` | UART **control**: bit 4 on | – | B rw, S rw, P rw | F · [console.rs](../../../rust-sdk/jt5295/src/console.rs) |
| `9084` | UART **divider**: clock / rate − 1. Reads 0 whatever it holds | 0 | B w, S w, P rw | M, F · [console.rs](../../../rust-sdk/jt5295/src/console.rs) |
| `9088` | UART **data** | – | R rw, B w, S rw, P w | F · [console.rs](../../../rust-sdk/jt5295/src/console.rs) |
| `908c` | UART **status**: 0 a byte has come, 1 a byte is sent; writing `10` acknowledges the first, `1` the second | – | R rw, B rw, S rw, P rw | F · [console.rs](../../../rust-sdk/jt5295/src/console.rs) |
| `9090` | I2C **divider**: clock / (5 f) − 1 | – | S w, P w | F, M · [sensor.rs](../../../rust-sdk/apx/src/sensor.rs) |
| `9094` | I2C **control**: bit 7 on | – | S rw, P rw | F, M · [sensor.rs](../../../rust-sdk/apx/src/sensor.rs) |
| `9098` | I2C, byte received | – | S r, P r | F, M · [sensor.rs](../../../rust-sdk/apx/src/sensor.rs) |
| `909c` | I2C, byte to send | – | S w, P w | F, M · [sensor.rs](../../../rust-sdk/apx/src/sensor.rs) |
| `90a0` | I2C **command**: `80` start, `10` send, `28` receive the last byte, `40` stop; bit 0 acknowledges | – | S rw, P rw | F, M · [sensor.rs](../../../rust-sdk/apx/src/sensor.rs) |
| `90a4` | I2C **status**: 0 done, 7 not acknowledged by the other side | – | S r | F, M · [sensor.rs](../../../rust-sdk/apx/src/sensor.rs) |
| `90cc` | Second I2C: divider, as `0x9090` | – | S w | F |
| `90d0` | Second I2C: control | – | S rw | F |
| `90d4` | Second I2C: byte received | – | S r | F |
| `90d8` | Second I2C: byte to send | – | S w | F |
| `90dc` | Second I2C: command | – | S rw | F |
| `90e0` | Second I2C: status | – | S r | F |

## Sound and ADC (`0x9100`–`0x9178`)

[audio.md](audio.md), [adc.md](adc.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9100` | Microphone **control**: 0 record, 1 analog part on, 2 and 3 take the address and length, 14 set, 21:16 the rate (hex `17` 16 kHz, `0b` 32 kHz) | – | S rw, P rw | F, M · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9104` | Microphone: written `007c0002` | – | S w, P w | F, ? · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9108` | Microphone: address of the next block | – | S w, P w | F, M · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `910c` | Microphone: words of the next block, less one | – | S w, P w | F, M · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9110` | Microphone: `780a0000` + a gain | – | S w, P w | F, I · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9114` | Microphone **status**: 0 block full, 1 block half full, 2 ready to start; writing `100`, `200`, `400` acknowledges them; 17:16, 30, 31 switch parts on | – | S rw, P rw | F, M · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9118` | Microphone: gains (`5550000f` and others), bits 0 and 3 on | – | S rw, P rw | F, I · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `911c` | Microphone: written `40003000` | – | S w, P w | F, ? · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9120` | Microphone: written `01007800` | – | S w, P w | F, ? · [microphone.rs](../../../rust-sdk/jt5295/src/audio/microphone.rs) |
| `9140` | Loudspeaker **mode**: `202c` while playing, `10020` idle | – | S w, P w | F · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9144` | Loudspeaker: words of the next block, less one | – | S w, P w | F, M · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9148` | Loudspeaker: address of the next block | – | S w, P w | F, M · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `914c` | Loudspeaker: `8` starts; `7` stops and acknowledges | – | S rw, P w | F, M · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9150` | Loudspeaker **status**: 2 nothing left to play; 0 and 1 also looked at by the stock handler (`0x0202baf0`) | – | S r, P r | F, M · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `9158` | Loudspeaker: samples of the next block; reads as the samples left | – | S w, P rw | F, M · [speaker.rs](../../../rust-sdk/jt5295/src/audio/speaker.rs) |
| `915c` | **Codec's registers**: 31 busy, 30 write, 29:24 number, 23:0 value | – | S rw, P w | F, M · [mod.rs](../../../rust-sdk/jt5295/src/audio/mod.rs) |
| `9160` | Value read from the codec | – | S r, P r | F, M · [mod.rs](../../../rust-sdk/jt5295/src/audio/mod.rs) |
| `9170` | ADC **control**: 3:0 channel, 4 on, 6 busy, 7 start (when it goes up), 11:8 the channel after this conversion if 12 is set | – | B rw, S rw, P rw | M, F · [adc.rs](../../../rust-sdk/jt5295/src/adc.rs) |
| `9174` | ADC **divider**: clock / (2 f) − 1; 71 for 1 MHz. Write only | – | B w, S w, P w | F · [adc.rs](../../../rust-sdk/jt5295/src/adc.rs) |
| `9178` | ADC **result**, 10 bits | – | B r, S r, P r | M · [adc.rs](../../../rust-sdk/jt5295/src/adc.rs) |

## Flash SPI, DMA (`0x9244`–`0x927c`)

[spi-flash.md](spi-flash.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9244` | **Start**: `1` one byte, `20000` then `2` a DMA transfer; set up with `03ff0000` | – | R rw, S w, P w | F, M · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9248` | **Done**: bit 0 the byte, bit 1 the DMA transfer | – | R r, S rw, P w | F, M · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `924c` | **Divider**: 36 MHz / f − 1 (stock `0x02029e74`) | – | R w, S w, P w | F · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9250` | **Data**, one byte | – | R rw, S rw, P w | F, M · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9254` | DMA: words less one | – | R w, S w, P w | F, M · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9258` | DMA: address in RAM | – | R w, S w, P w | F, M · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `925c` | DMA: `06000000` written before each transfer | – | R w, S w, P w | F, ? · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9260` | 16-bit check value (a CRC, I) of what the flash sends while bit 4 of `9000` is set; `ffff` to start (`0x103b34`, compared at `0x1006e8`) | – | R rw, S w, P w | F, ? · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9264` | **Key feedback**: the polynomial of the sequence that changes what is read | – | R w, S w, P w | M · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `9268` | **Key state**: moves on with each word or byte while bit 5 of `0x9000` is set; 0 changes nothing | – | R rw, S w, P w | M · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `926c`, `9270` | Written `0fffffff` at the set-up | – | R w, S w, P w | F, ? · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |
| `9274`, `9278`, `927c` | Written 0 at the set-up; the ROM writes the first two for a DMA (`0x101220`) | – | R w, S w | F, ? · [flash.rs](../../../rust-sdk/jt5295/src/flash.rs) |

## Order of access to the RAM chip (`0x9280`–`0x92e0`)

Written once at the stock start from a table at `0x0206a20c`. That they decide who gets the RAM first is inferred from their form, a priority and a limit for each of twelve users.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9280` | One bit for each of the same users? The SD driver sets bit 12 (`0x02027eb8`) | – | S rw, P rw | F, ? · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `92a4`, `92b4`, `92b8`, `92c0`, `92c4`, `92c8`, `92cc`, `92d0`, `92d4`, `92d8`, `92dc`, `92e0` | One user each: 31:16 a limit, 15:8 a code of its own (`10`–`1e`), 7:3 a priority, 0 on (`0x02027c68`). Which user is which is not worked out | – | S w | F, ? |

## Timers (`0x9800`–`0x983c`, `0x98a8`–`0x98b4`, `0x9900`–`0x9908`)

[timers.md](timers.md). Four timers of the same layout, 10 apart. **Timer 0 is the 32768 Hz counter** that our library and the stock firmware count time with.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9800`, `9810`, `9820`, `9830` | **Control**: 0 and 3 set to run and interrupt, 1 pulse output mode, 10:8 = 7 the 32768 Hz oscillator (timer 0), 13:11 divider by 2^n | `9800` = `701` after the ROM, `721` in our programs | R rw, B rw, S rw, P r | M, F · [interrupts.md](../../../re/interrupts.md), [clock.rs](../../../rust-sdk/jt5295/src/clock.rs) |
| `9804`, `9814`, `9824`, `9834` | **Count**. Timer 0: 14 bits at 32768 Hz | – | R rw, B rw, S w, P r | M · [cpu.md](../../../re/cpu.md) |
| `9808`, `9818`, `9828`, `9838` | **Period** less one; `3fff` for timer 0 | `9808` = `3fff` | R w, B w, S w, P r | M, F · [clock.rs](../../../rust-sdk/jt5295/src/clock.rs) |
| `980c`, `981c`, `982c`, `983c` | **Compare**, for the pulse output (`0x02029428`) | – | S w | F |
| `98a8`, `98ac`, `98b0`, `98b4` | **Status** of timers 0–3: writing it with bit 5 set acknowledges the interrupt; `30` written for the pulse output | – | S rw | F |
| `9900` | **Free counter**: `42` clears and starts, `40` stops (`0x0202939c`) | – | S w | F |
| `9904` | Free counter: limit, `ffffffff` | – | S w | F |
| `9908` | Free counter: count, 32 bits, at the CPU's clock (inferred from the 5 s limit the stock firmware sets) | – | S rw | F, I |

## USB transceiver and packets (`0x9840`–`0x9870`)

[usb.md](usb.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9840` | **Transceiver control**: many bits, set in steps (`0x0202cee8` from `21307400`; ROM `0x105d20`). Bit 8 set by the ROM if bit 0 of the third factory word is 1. 31:30 read 0 when the ROM may serve this controller (`0x1038cc`). Bits 0, 2, 18, 19 cleared to let go of the bus | – | R rw, S rw, P rw | F, ? · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `9844` | **Packet to send**: 12:0 length, bit 13 + n endpoint n. Read: bit 19 + n which of the two buffers is next for sending on n; 26 for receiving on 1 | – | S w, P rw | O, F · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `984c` | Endpoint 0: address of its packets, `8000` | – | R w, S w, P w | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `9850`, `9858`, `9860`, `9868` | Endpoints 1–4: address of the packets **to** the computer | – | R w, S w | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `9854` | Endpoint 1: address of the packets **from** the computer | – | R w, S w, P w | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `9870` | Transceiver: 31:30 = 2 (ROM `0x105ecc`) | – | R rw, P rw | F, ? · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |

## SD card (`0x9880`–`0x989c`)

[sd.md](sd.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `9880` | **Control and state**: 0 on, 1 receive (0) or wait for the card and send (1), 2 four data lines; read: 11 and 16 transfer errors, 15 data done, 17 command done, 19 no reply, 20 card ready, 22:21 = 2 sector taken | – | R rw, S rw, P rw | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `9884` | **Event**: writing the low bits sends the command (1 short reply, 2 none, 3 long, 5 short and wait), 4 receives data; 15 and 17 written 1 acknowledge | – | R w, S rw, P rw | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `9888` | **Divider**, 8 bits: clock / f − 1. Stock: 239 to identify (`0x0205c4bc`) | – | R w, S w, P w | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `988c` | Address of a long reply, `2000` | – | R w, S w, P w | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `9890` | DMA: address in RAM | – | R w, S w, P w | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `9894` | DMA: bytes; 0 at the end of a transfer | – | R w, S w, P w | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `9898` | **Command**: number + `40` | – | R rw, S w, P w | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |
| `989c` | **Argument**; then the short reply | – | R rw, S rw, P rw | F, M · [sd.rs](../../../rust-sdk/jt5295/src/sd.rs) |

## Memory chip set-up and factory words (`0x98c0`–`0x98cc`, `0x9940`–`0x9948`)

ROM only.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `98c0` | Set-up of a RAM chip (`0x103d94`): control, from the caller's record, then bit 7 | – | R rw | F, I |
| `98c4` | The same: commands `11`, `16`, `13`, `12` one after the other; bit 6 done | – | R rw | F, ? |
| `98c8` | The same: from the caller's record | – | R w | F, ? |
| `98cc` | The same: a word that goes with command `13` | – | R w | F, ? |
| `9940` | **Factory words**: write 0, wait for bit 3 of `0x9944`, read a word; three times (`0x1039d0`). The first, XORed with `5e0651f1`, is the flash key the start-up passes on; the second and third hold trims for the battery's reference and for `0x8868` | never read on this camera | R rw | F, I · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `9944` | Factory words: 0 on, 3 done, 1, 2 cleared before; 9 set at the end | – | R rw | F, I · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |
| `9948` | Factory words: divider, written `a` | – | R w | F, I · [bootrom-hidden.md](../../../re/bootrom-hidden.md) |

## USB controller (`0xa000`–`0xa180`)

[usb.md](usb.md). A Mentor MUSB: byte register n of its manual is at `0xa000` + 4 n. The names are the manual's. Registers from `0xa040` to `0xa064` are those of the endpoint chosen in INDEX. The ROM reaches them through a table (`0x106794`).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `a000` | `FADDR`: the address the computer gave | – | S w, P w | O, F · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a004` | `POWER`: 4 high speed is on, 5 high speed allowed, 6 connect | – | R rw, S w, P rw | M, F · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a008` | `INTRTX`: bit n, endpoint n has sent; bit 0 endpoint 0 | – | S r, P r | O, F · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a010` | `INTRRX`: bit n, endpoint n has received | – | P r | O, F · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a018`, `a01c` | `INTRTXE`: which of the first may interrupt, low and high byte | – | S rw, P rw | F, G · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a020`, `a024` | `INTRRXE`: which of the second, low and high byte | – | S w, P rw | F, G · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a028` | `INTRUSB`: 0 suspend, 1 resume, 2 reset | – | S r, P r | F, G · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a02c` | `INTRUSBE`: which of these may interrupt | – | S rw, P w | F, G · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a038` | `INDEX`: the endpoint chosen | – | S rw, P w | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a03c` | `TESTMODE`: 0 | – | S w | F, G |
| `a040`, `a044` | `TXMAXP`: largest packet to send, low and high byte | – | S w, P w | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a048` | `TXCSRL`, or `CSR0` with endpoint 0: see usb.md | – | S rw, P rw | F, O · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a04c` | `TXCSRH`: 5 send, 6 isochronous | – | S w, P rw | F, O · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a050`, `a054` | `RXMAXP`: largest packet to receive | – | S w, P w | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a058` | `RXCSRL`: 0 a packet is there, 4 drop it, 5 stall, 7 count from DATA0 | – | S rw, P rw | F, O · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a05c` | `RXCSRH` | – | S w, P w | F, G · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a060`, `a064` | `RXCOUNT`: bytes received | – | S r, P r | F, O · [usb-musb.md](../../../re/soc/usb-musb.md) |
| `a080` | Endpoint 0's data, byte by byte | – | – | O · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `a180` | The stock start writes 3 (`0x0202cec0`). Offset `60`: the soft reset in some versions of the manual | – | S w | F, G, ? |

## Screen controller (`0xa800`–`0xa86c`)

[display.md](display.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `a800` | **Control**: 0 on, 1 send, 4 on during use, 5 wait for the tearing line, 6 option | – | S rw, P rw | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a804` | **Events**: 0–4 (3 frame sent, 4 tearing line); writing bit 8 + n acknowledges, 16 + n lets it interrupt (line 4); 7 and 15 another one; 23 set; 31 ready for a byte | – | S rw, P rw | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a808` | Bus pulse length less one (stock 7) | – | S w, P w | F · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a80c` | Polarities and options (`0x02030450`); `44` here | – | S w, P w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a810` | Which data lines count (low 24 bits, `ff`) and options (31:24, `09`) | – | S rw, P w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a814`, `a818`, `a81c`, `a820`, `a824`, `a828`, `a82c`, `a830`, `a834`, `a838` | Written 0 here (`0x0203059c`…). Probably for panels with sync lines | – | S w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a840`, `a844` | Width, height | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a848`, `a84c` | Width − 1, height − 1 | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a854` | Bytes to send, less one | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a858` | **One byte** to the panel; wait for bit 31 of `0xa804` after | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a85c` | How a pixel is cut into bytes: `02100008` for RGB565, bit 31 inverts (stock) | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a860`, `a864` | Written 0 here | – | S w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `a868`, `a86c` | More of the cutting: 0 here | – | S w, P w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |

## Sensor input (`0xb000`–`0xb1e8`)

[capture.md](capture.md). Stock routines `0x0202ef94`–`0x0202ff5c`.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `b000` | **Control**: 0 on, 1 and 2 polarities, 3 option, 7:6 type − 1, 9:8 order of the bytes, 11:10, 15:12, 18:17, 25:22, 29:26 options | – | S rw, P rw | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b004` | **Parts on**: 16 window of the smaller picture, 17 scaler, 18 and 19 second reduction, 20–22 more (`0x0202e1d4`) | – | S rw, P rw | F · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b008` | Bit 19 written: take the settings; reads 0 once they are taken | – | S rw, P rw | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b00c` | **Events**: 0 raw picture done, 1 scaled picture done, 3 frame start, 15:14, `e0970` errors; writing 1 acknowledges | – | S rw, P rw | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b014` | Events that may interrupt (line 14); 31 all of them | – | S rw, P rw | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b018` | **Transfers on**: 18 the next scaled picture, 21 it needs 18 each time, 19 and 20 to the second JPEG block, 16 and 30:28 raw ones, 17 | – | S rw, P rw | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b01c` | (height − 1) << 16, width − 1 of the sensor's picture | – | S w, P w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b020`, `b024` | Window: start, end (`0x0202f864`) | – | S w | F |
| `b028`, `b02c` | Window of a smaller picture, x and y (`0x0202fcac`) | – | S w | F |
| `b030`, `b034` | Part to scale, x and y: end << 16, start | – | S w, P w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b038`, `b03c` | Second reduction, x and y (`0x0202fe10`) | – | S w | F, ? |
| `b040`, `b044`, `b048`, `b04c` | Raw picture, second set: two addresses, bytes in a line, bytes in all (`0x0202f310`) | – | S w | F |
| `b050`, `b054`, `b058`, `b05c` | Raw picture, first set: the same (`0x0202f29c`) | – | S w | F |
| `b060`, `b064` | **Scaled picture**: address of brightness, of colour | – | S w, P w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b068` | Bytes from line to line of the scaled picture | – | S w, P w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b070` | Written by `0x0202f808`. Unknown | – | S w | F, ? |
| `b180` | height << 16, width of the scaled picture | – | S w, P w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b184`, `b188` | Ratios, x and y: (source << 16) / (target / 2) | – | S w, P w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |
| `b18c`–`b1e8` | The scaler's 24 filter words | – | S w | F, M · [capture.rs](../../../rust-sdk/apx/src/capture.rs) |

## Second JPEG block (`0xb800`–`0xb954`)

[jpeg.md](jpeg.md), "Second block". It compresses the sensor's picture as it comes. Its first registers have the places of those of the first block (`0xb800` + n for `0xc000` + n), from which the names are taken.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `b800` | **Control**: 8 start, 9 stop, 20:19 mode, 26:23 number of the quantizer | – | S rw, P w | F |
| `b80c` | Size of the picture: width << 16, height | – | S w | F |
| `b810`, `b814` | Output: start; end with bits 29:28 set | – | S w | F |
| `b818` | Output: where it is | – | S r | F, I |
| `b81c` | Output: end of the last picture | – | S r | F, I |
| `b820`, `b824` | Input: brightness, colour | – | S w | F |
| `b830` | Written with the set-up; `JPHCNT` in the first block | – | S w | F, I |
| `b83c` | Interrupt choice (line 16) | – | S rw | F |
| `b840` | **Flags**: 0 and 6 done, 3 and 7 errors, 4, 11:9 | – | S r | F |
| `b850`, `b854`, `b858`, `b85c`, `b860`, `b864`, `b868`, `b86c`, `b870`, `b874` | Overlays burnt into the picture: colours and on, sizes, places, addresses | – | S rw | F, I |
| `b878` | Size after scaling | – | S w | F |
| `b87c`, `b880` | Ratios, x and y | – | S w | F |
| `b884`–`b8a0`, `b8c4`–`b940` | The scaler's 40 filter words | – | S w, P w | F |
| `b8a4` | A count of lines, as `JPELINECNT` | – | S w | F, I |
| `b8b0` | Clears flags | – | S rw | F |
| `b94c`, `b950`, `b954` | A fourth overlay | – | S w | F, I |

## JPEG block (`0xc000`–`0xc148`)

[jpeg.md](jpeg.md). The names are the stock firmware's own: it prints them when it fails (`0x02030cbc`, texts at `0x0206adf4`).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `c000` | `JPCON1`, **control**: 0 on, 5 decode, 6 and 29 start decoding, 8 start encoding, 7 stop, 16 vertical colour sampling 1, 26:23 quantizer number | – | S rw, P rw | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c004` | `JPCON2` | – | S rw, P w | F, ? · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c008` | `JPCON3`, only printed | – | S r | F, ? |
| `c00c` | `JPSIZE0`: width << 16, height of the file's picture | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c010`, `c014` | `JPOBAS`/`JPOYADR`, `JPOEND`/`JPOUVADR`: encoding, start and end of the file (end with 29:28 set); decoding, brightness and colour | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c018` | `JPOPTR`: where the output is | – | S r | F |
| `c01c` | `JPOLTA`: end of the file written, rounded up to 8 | – | S r, P r | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c020`, `c024` | `JPIBAS`/`JPIYADR`, `JPIEND`/`JPIUVADR`: decoding, start and end of the file (end 0: none given); encoding, brightness and colour | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c028` | `JPIPTR` | – | S rw, P w | F · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c02c` | `JPUBIT`: bits to skip in the first word, 0, 8, 16 or 24 | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c030` | `JPHCNT`: `03000258` for encoding | – | S rw, P w | F, ? · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c034` | `JPDRI`: restart interval | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c038` | `JPBSHADDR`, only printed | – | S r | F, ? |
| `c03c` | `JPINTCON`: `80000160` decoding, `80000055` encoding | – | S rw, P w | F · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c040` | `JPFLG`, **flags**: 6 done; errors `3120` decoding, `89` encoding | – | S r, P r | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c044`, `c048` | `JPLS`, `JPES`, only printed | – | S r | F, ? |
| `c04c` | `JPCOM`: tables of the three components and vertical sampling | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c050` | `JPTINF`: colour of the overlays, bit 26 − n overlay n on | – | S rw | F, I |
| `c054`, `c058`, `c05c` | `JPT0SIZE`…: sizes of the three overlays | – | S rw | F |
| `c060`, `c064`, `c068` | `JPT0POS`…: their places | – | S rw | F |
| `c06c`, `c070`, `c074` | `JPT0BASE`…: their addresses | – | S rw | F |
| `c078` | `JPSIZE1`: size after scaling | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c07c`, `c080` | `JPXSCALE`, `JPYSCALE` | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c084`–`c0a0`, `c0c4`–`c140` | The scaler's 40 filter words, the first eight apart | – | S w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c0a4` | `JPELINECNT`: lines ready to encode; written 8 then 800 | – | S rw, P w | F, I · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c0a8`, `c0ac` | `JPDCXCROP`, `JPDCYCROP`, only printed: a crop when decoding | – | S r | F, I |
| `c0b0` | `JPFLG_CLR`: clears flags; `ffc` or all | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c0b4` | `JPPAUSECNT`, only printed | – | S r | F, ? |
| `c0b8`, `c0bc` | `JPDCYBASE`, `JPDCUVBASE` | – | S rw | F, ? |
| `c0c0` | `JPDMAOUTX32`: source width << 16, bytes from line to line of the output | – | S rw, P w | F, M · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |
| `c144` | `DCTIMER`: a time limit? | – | S rw | F, ? |
| `c148` | `DEBLOCK`: `22105105` | – | S rw, P w | F, ? · [hw.rs](../../../rust-sdk/apx/src/jpeg/hw.rs) |

## Compositor (`0xc800`–`0xc92c`)

[display.md](display.md). It puts pictures together and hands the pixels to the screen controller.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `c800` | **Control**: 0 on, 1 start | – | S rw, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c804`, `c808` | Written `f` and 0 | – | S w, P w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c80c` | **State**: 0 done (cleared by writing 0), 9 looked at before a start | – | S rw, P rw | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c810` | (height − 1) << 16, width − 1 of what goes out | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c814` | Background colour, 8 bits each | – | S w, P w | F · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c818` | **Parts on**: 0 main picture, 1 and 2 overlays 0 and 1, 4 its place in `0xc860`, 7 scaler, 10:8 order of the pixels, 12 option, 13 conversion of `0xc838`, 14 gamma tables, 18:15 output format, 19 with `0xc864`, 20 the matrix, 21–31 more. `52081` for a plain picture | – | S rw, P w | F, M, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c81c` | Three numbers (`0x0202e408`); `707`. With 0 no colours | – | S w, P w | F, ? · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c820` | (height − 1) << 16, width − 1 of the main picture as it is read from memory, before the order turns it | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c824` | Its place, y << 16, x | – | S w, P w | F · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c828`, `c830` | Its brightness and colour planes, multiples of 32; the pixel read first, by the order | – | S rw, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c82c`, `c834` | Their bytes from line to line, divided by 4 | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c838` | Colour adjustment, four fields; `4000` for none | – | S w, P w | F, I · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c83c`, `c840`, `c844`, `c848` | **Overlay 0**: size, place, address, length | – | S rw | F |
| `c84c`, `c850`, `c854`, `c858` | **Overlay 1**: the same | – | S rw | F |
| `c85c` | Options of the overlays | – | S rw | F, ? |
| `c860` | Place of the main picture on the background | – | S w | F |
| `c864`, `c868` | With bit 19 of `0xc818` | – | S w | F, ? |
| `c86c`, `c870`, `c874`, `c878` | A 3 by 3 matrix, with bit 20 of `0xc818` | – | S w | F, I |
| `c87c` | Read only by the stock firmware | – | S r | F, ? |
| `c880`–`c91c` | The scaler's 40 filter words | – | S w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c920`, `c924` | Ratios, x and y: source / target, `10000` for 1 | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |
| `c928`, `c92c` | Size before and after the scaler, both turned with orders 4 and 5 | – | S w, P w | F, M · [lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs) |

## Block at `0xd000`

Clock gate `0x8844` bit 1, reset `0x8880` bit 4, line 27. Two routines (`0x0202df14`, `0x0202e080`) pack runs of equal bytes, for the overlays (M). See [copy.md](copy.md).

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `d000` | Address of the first word of the source, or of the last to read it backwards | – | S w | F |
| `d004` | Words of the source | – | S rw | F |
| `d008` | Destination | – | S w | F |
| `d00c` | Words written, read at the end | – | S r | F |
| `d010` | Words the destination has room for | – | S w | F |
| `d014` | **State**: 0 and 1 done; written back to acknowledge | – | S rw | F |
| `d018` | **Control**: 0 on, 1 start, 4 direction, 13:12 interrupts | – | S rw | F |

## Second USB controller (`0xd800`–`0xd850`)

[usb.md](usb.md), "The other controller". The ROM can use it in place of the first (`0x105c68`, line 29); our driver and the stock firmware only touch a few.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `d800` | The ROM and our driver write `f0` once `0xd804` is ready | – | R rw, P w | F, ? · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `d804` | Written `1f`; bit 3 read as 1: ready | – | R rw, S rw, P rw | F, ? · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `d808` | Written 0; the ROM also puts a number there (`0x1020c0`) | – | R w, P w | F, ? · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `d80c` | Bits 12:11 set | – | R rw, P rw | F, ? · [core.rs](../../../rust-sdk/jt5295/src/usb/core.rs) |
| `d810` | Command, with many values (`0x104fcc`…) | – | R w | F, I, ? |
| `d818`, `d81c`, `d820` | Written 0, `300`, `100` at the set-up | – | R w | F, ? |
| `d834` | State or data, read after a command | – | R r | F, ? |
| `d840` | Copy of a packet: 0 on, 2 direction (`0x0202d44c`, ROM `0x105028`) | – | R rw, S rw, P rw | F, I |
| `d844` | Bit 0 done | – | R r, S r | F, I |
| `d848`, `d84c` | Two addresses | – | R w, S w | F, I |
| `d850` | Length less one; starts it | – | R w, S w | F, I |

## RAM chip controller (`0xf800`–`0xf8ac`)

Only the bootstrap touches it, from on-chip RAM, to find the timing at which the RAM chip answers (`0x03e8`–`0x1100`). Its log line is `PSRM:` and the size. **A program never needs these**, and code that runs from the RAM chip cannot change them safely.

| Register | What | Seen | Used by | Known |
|---|---|---|---|---|
| `f800`, `f804`, `f810` | Written at the set-up | – | B w | F, ? |
| `f818` | Read and written at the set-up | – | B rw | F, ? |
| `f81c` | Bits 8:1 and 18:11 two timing numbers from 0 to 255, bits 0 and 10 on (`0x0fdc`) | – | B rw | F, I |
| `f820`, `f828`, `f82c`, `f830`, `f834`, `f838`, `f83c` | Written at the set-up | – | B w | F, ? |
| `f840`, `f844`, `f848` | Read. Unknown | – | B r | F, ? |
| `f858`, `f85c` | Written. Unknown | – | B w | F, ? |
| `f860` | Read. Unknown | – | B r | F, ? |
| `f864`, `f868`, `f86c`, `f870`, `f874`, `f878`, `f87c`, `f880`, `f884`, `f888`, `f88c`, `f890`, `f894` | Written. Unknown | – | B w | F, ? |
| `f898` | 7:0 and 15:8 the two timing numbers in force (`0x0fbc`) | – | B r | F, I |
| `f8a4` | Written. Unknown | – | B w | F, ? |
| `f8ac` | Read and written. Unknown | – | B rw | F, ? |
