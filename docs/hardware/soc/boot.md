# Starting up

The ROM's code in full, as pseudocode: [bootrom](bootrom.md). How to build a program and the ways to load one: [programs](programs.md).

## In short

1. Power on or reset. The CPU starts in the BootROM, in a part that cannot be read but was worked out (`0x100300`).
2. The ROM tries its sources in turn: **flash twice, flash on other pins, SD card, then USB**, where it stays.
3. A source is good if it holds a **header** with `BLDR`. The ROM loads what the header says and jumps to it.
4. The ROM starts neither the supplies of the board nor the PSRAM: the program it enters has the on-chip RAM, a slow clock and a camera that goes off when POWER is let go, until it has done
   [what a program needs](overview.md#what-a-program-needs).

(M for the order, seen on a camera one instruction at a time; F for the rest, from the ROM's code.)

## The ROM's sources

A table of nine at `0x106234`, walked from the last to the first (F). The first word of a turn is the state of three pins: bit 1 always, bit 2 PE10, bit 3 PA3, sampled only if bit 15 of `SYS_78` (`0x8878`) and bit 0 of
`SYS_08` (`0x8808`) are set (`0x103d30`); else 0. On this camera it was 0, so 9 to 6 were passed over (M).

| # | Routine | When | Source |
|---|---|---|---|
| 9 | `0x103364` | pins 2 | clocked port, register `SYS_04` (`0x8804`): words of 16 bits to on-chip RAM from 0, then a jump to `0x10` |
| 8, 7 | `0x103484`, `0x1035e4` | pins 6, 10 | second SPI: a length of two bytes, data to on-chip RAM, a jump to `0x10` |
| 6 | `0x103730` | pins 14 | UART: sends `S`, waits for `:` |
| 5, 4 | `0x1037bc` | always | flash on PA8, PA10, PA11 |
| 3 | `0x1037f8` | always | flash with chip select PA9 |
| 2 | `0x103834` | always | SD card, one data line |
| 1 | `0x10385c` | always | USB loader; there is nothing before it, so it stays |

**A valid flash always wins over the card** (M, by a restart and by a power-on). A flash or card without a header gives the turn to the next source (F, `0x1006d4`). A start from a card was not seen on a camera.

## The header

At the start of the flash or card, or of a partition of the card; if the first byte is `eb` (the jump of a FAT boot sector) the ROM goes on behind it (F, `0x100478`). One sector of 512 bytes. Offsets from its
start; numbers are little endian. "Here": what to write for this camera's flash, which is what the cameras are sold with (F).

| Offset | Size | What | Here |
|---|---|---|---|
| `0x000` | 2 | 0; anything else: the header is itself the program and is entered at its first byte | `00 00` |
| `0x002` | 2 | 2 | `02 00` |
| `0x004` | 4 | `BLDR` | `42 4c 44 52` |
| `0x008` | 1 | not read | `0x00` |
| `0x009` | 1 | number of 16-byte steps before the fields from `0x020`, less one. The offsets below are for 1 | `0x01` |
| `0x00a` | 1 | flags, by bit: 0 call the code at `0x4c` before loading; 1 the third part of the key is in the header; 2 **no** sum over the sector (else its 512 bytes must add up to 0, modulo 256); 7 the program is read with the key | `0x05` |
| `0x00b`–`0x01f` | | not read, but `0x00e`, where `55 aa` is also accepted | zeros |
| `0x020` | 4 | address to load to | |
| `0x024` | 4 | first sector of the program, counted from the header's | |
| `0x028` | 4 | number of sectors of 512 bytes | |
| `0x02c` | 4 | address to enter | |
| `0x030` | 4 | its low half is compared with a CRC-16 of what was loaded, **only** from the flash and with bit 7 of byte `0x039` set; also the second part of the key | any |
| `0x034` | 4 | with flag 1: XORed with the words at `0x038` and `0x03c`, the third part of the key | any |
| `0x038` | 1 | flash: 0 for a NOR chip, else the page size of a NAND chip as a power of 2 | `0x00` |
| `0x039` | 1 | flash, how it is read, by bit: 1:0 lines the chip sends data on, less one; 2 those lines for the address too; 3 by DMA, else byte by byte; 5 one more address byte, the highest; 6 the address byte 23:16 is not sent; 7 a wrong CRC makes the header invalid | `0x08` |
| `0x03a`, `0x03b` | 1, 1 | flash: number of bytes sent after the address before the data, and their value | `00 00` |
| `0x03c`–`0x03f` | 1 each | flash commands: read status, which status register, read page, **read**. The first three are those of a NAND flash (`0f c0`: its status; `0x13`: load a page): the ROM sends them, with these same values of its own, before it reads the header, to whatever chip is there, and a NOR chip's answer to them does not matter; after the header they are used only when byte `0x038` says the flash is a NAND one. **For a NOR chip, as this camera's, only the last counts**: `0x03`, read. A NOR chip's own status command, `0x05`, is not part of the header: the ROM never asks a NOR chip for its status | `0f c0 13 03` |
| `0x040` | 4 | clock divider: of the flash (to `SPI0_BAUD` (`0x924c`)), or of the card (to `SD_BAUD` (`0x9888`)) | `05 00 00 00` |
| `0x044`, `0x048` | 4, 4 | flash: two settings for a routine of the ROM that maps the flash (they go to `SPI0_08` (`0x9008`) and `SPI0_278` (`0x9278`)); the start-up does not use them | `10 00 08 00`, `03 02 00 00` |
| `0x04c` | | code called before loading, if flag 0 | [below](#code-before-the-load) |
| `0x1fe` | 2 | `55 aa` | |

**The least header for this camera's flash**, whole: sector 0 is these bytes and zeros everywhere else, and the program is in the sectors after it. Here a program of 2 sectors, loaded to on-chip RAM at `0x2000` and
entered there:

```
000  00 00 02 00 42 4c 44 52  00 01 04 00 00 00 00 00      . . . . B L D R   0x009 = 01, flags 0x00a = 04: no sum
010  00 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00
020  00 20 00 00 01 00 00 00  02 00 00 00 00 20 00 00      load to 0x2000, from sector 1, 2 sectors, enter 0x2000
030  00 00 00 00 00 00 00 00  00 08 00 00 0f c0 13 03      0x039 = 08: by DMA.  0x03c-0x03f: the commands, 03 = read
040  05 00 00 00 00 00 00 00  00 00 00 00 00 00 00 00      the flash's clock divider
050  00 … (zeros)
1f0  00 00 00 00 00 00 00 00  00 00 00 00 00 00 55 aa      0x1fe: 55 aa
200  the program's first sector
```

What each needs, and what happens without (F, in the ROM's code. The image above, and the lines on `BLDR`, the sum, `55 aa`, `0x03f`, `0x039` and `0x040`, were each run in an emulator that executes the ROM; **none on a camera**):

| Bytes | Without them |
|---|---|
| `02 00` at `0x002` and `BLDR` at `0x004` | no header: the ROM takes the sector for a partition table if it ends with `55 aa`, finds no partition with one, and goes to its next source |
| `0x009` = 1 | the fields are looked for elsewhere: with 0 the address to load to is at `0x010`, and so on |
| bit 2 of `0x00a`, or the 512 bytes adding up to 0 | the header is passed over, and the next source has its turn |
| **`55 aa` at `0x1fe`** (or at `0x00e`) | the same: passed over. With nothing valid in the flash or on a card the ROM ends in its USB loader, and the camera shows nothing |
| **`0x03f` = `0x03`**, the read command | **not passed over**: the ROM sends the chip the command `00` in its place, loads whatever comes back and enters it. `0x03c`–`0x03e` are not used with a NOR chip once the header is read; write `0f c0 13` as the cameras do |
| `0x039` = `0x08` | 0 there reads byte by byte and loaded the same in the emulator |
| `0x040` = 5 | 0 there loaded the same in the emulator, which does not model the flash's clock: keep the cameras' 5 |
| the four words at `0x020` | they are the program's |

Bit 0 of `0x00a` is clear here, so no code of the header is called: a program for the PSRAM needs it set, and that code ([below](#code-before-the-load)). The cameras' own header has `0x05` there.

**Before the ROM reads the header** it sends a flash, whatever its kind, three commands of a NAND chip (F, `0x1014c0`): `ff` (reset); `0f c0` (read the status), up to ten times while the answer says busy; and `13` with a
page number if it still does. They are the ROM's own, the same values as the cameras' `0x03c`–`0x03e`, sent before any header is known. A NOR chip knows none of them, and what it answers does not matter:
the ROM then reads sector 0 with `0x03` (M: this camera's NOR flash starts so at every power-on). Seen on the wires or in an emulator's log, they are not a fault of the image.

- The fields from `0x038` to `0x03f` and `0x044` on are taken from a flash only; from a card only the divider is.
- How the CRC-16 is computed is not known (the chip does it, register `SPI0_260` (`0x9260`)): leave bit 7 of `0x039` clear, as the cameras as sold do. Their program is not checked at all.
- With `0x03` as the read command the ROM sends `0x03`, three address bytes, and reads: every NOR chip of this kind takes it.
- The values of "Here" were not tried changed on a camera.

**The key** of a program stored scrambled ([what it does](spi-flash.md#the-key)) is the first sector (`0x024`) XOR the word at `0x030` XOR a third part (F, `0x100c00`): from the header with flag 1, else the first factory word (probably eFuse) XOR `5e0651f1`. The card uses the same header and makes the same calls; but the chip does not change what comes from a card (M).
If the result is 0, `5e0651f1` is the key. The header itself is never scrambled. The sequence starts again at each call of the reading routine and goes on through all its sectors (F, `0x101278`).
The word that lets the flags set the key, `0x10017c`, was seen on the camera (M). Flags 1 and 7 were not tried on a camera.

## Code before the load

The ROM loads the program in one go and enters it. A program for the PSRAM therefore needs the chip [started](ram.md) **before** the load, and the header's code is the place for it: with flag 0 the ROM calls offset
`0x4c` of the header, which lies at on-chip `0x4a00`, on the ROM's stack.

| Register | On entry |
|---|---|
| r3 | `0x104a68`, the ROM's services: `l.addi r3,rS,n` then `l.jalr rS` (rS a copy of it) calls service n; its arguments are the words behind the call, and it returns behind them |
| r4 | the routine that reads sectors from the source: read(to, sector, count, key), 0 if all went well. Sectors are counted from the start of the flash or card |
| r9 | return; r11 = 0 to go on with the load, anything else gives up this source |

**Which sector.** The read routine counts from the start of the flash or card, while the header's field `0x024` counts from the header's own sector: the ROM adds the two when it loads the program. The header's
sector is in the ROM's variables, the word at on-chip **`0x4f84`** (F): 0 for a flash, or for a card whose header is in its first sector; the partition's first sector for a header found in a partition. Code that reads
for itself adds it, as below.

Service 24 reads sectors through **r14**, so r4 goes there first; it takes its sector as a constant behind the call, which is right only for a header in sector 0, so the listing calls the read routine itself. The services:
[bootrom.md](bootrom.md#what-a-headers-code-can-call). There is room for 108 instructions before `55 aa`; more is done by loading a
first piece to the on-chip RAM and calling it (F: the cameras as sold do this, with 16 sectors loaded to 0, by service 24 and sector 1, so their image starts from a flash but not from a partition of a card):

```
    .nodelay
    l.sw    -12(r1), r14
    l.sw    -8(r1), r10
    l.sw    -4(r1), r9
    l.addi  r1, r1, -16
    l.addi  r10, r3, 0         # services
    l.ori   r14, r4, 0         # read
    l.lwz   r4, 0x4f84(r0)     # the header's sector
    l.addi  r4, r4, 1          #   the piece is in the 16 sectors behind it
    l.movhi r3, 0              #   to on-chip RAM, from 0
    l.addi  r5, r0, 16         #   16 sectors
    l.addi  r6, r0, 0          #   no key
    l.jalr  r14                # read(to, sector, count, key)
    l.movhi r7, hi(0x1238)     # the routine of the piece that sets the clock and starts the PSRAM
    l.ori   r7, r7, lo(0x1238)
    l.jalr  r7
    l.ori   r11, r0, 0
    l.lwz   r9, 12(r1)
    l.lwz   r10, 8(r1)
    l.lwz   r14, 4(r1)
    l.addi  r1, r1, 16
    l.jr    r9
```

(F for what the ROM passes and keeps. Run in an emulator of this camera that executes the ROM, from a flash and from a partition of a card, the piece's routine being [the example of ram.md](ram.md#example): the ROM called the code, the code read the piece and called its routine, which returned to it, and the ROM then loaded the program to the PSRAM and entered it. **Not run on a camera.**) r10 is kept for the services the code may
call further on. The same with service 24, for a header that is always in sector 0: `l.addi r3, r10, 24`, `l.jalr r10`, then the four words 0, 1, 16, 0.

The piece must stay below `0x4800`: the ROM keeps a list at `0x4800`, the header at `0x4a00`, another list at `0x4c00`, its stack below `0x4f6c` and its variables from `0x4f74`
([memory-map.md](memory-map.md#on-chip-ram)). The header's own address to enter may be in the on-chip RAM too: the piece then gets the CPU back once the program is loaded, sets up what the program expects and
calls it.

## State when a program starts

It depends on who started the program. Values read or worked out; blank: not known.

| | Entered by the ROM, from flash or card | Over USB, by the loader |
|---|---|---|
| Arguments | r3 the header's sector, r4 the entry, r5 read(to, sector, count, key), r6 close(): the source can still be read (F) | r3 the address a of the command, r4 its length, r5 its bytes 13–16 (F) |
| CPU clock | not on a PLL (the ROM clears bits 1:0 of `CLK_CON0` (`0x8848`)); rate not known, slow. PLL1 if the header's code set it (F) | 96 MHz, PLL1 (M) |
| Stack r1 | in on-chip RAM, below `0x4f6c` (F) | the same (F) |
| Return address r9 | the ROM: what the program returns in r11 is the start-up's next code, 6 "the next source" (F) | the loader, which then sends the answer of the command |
| `CPU_SR` (`0x0018`) | interrupts off, vectors the ROM's (F) | `0x00008082`: interrupts of vector `0x50` on, vectors the ROM's (M) |
| Caches | off (I) | off (I); **the instruction cache still holds code of whatever ran before the loader** (M) |
| Watchdog | running, time 5: 1.8 s (F) | running, fed by the loader until then (F) |
| `PIC_IE` (`0x4800`) | | `0x00808000`: lines 15 and 23 (M, in a loader reached from the original firmware) |
| Timer 0 | not started, unless the ROM passed through its USB source | runs, `TMR0_CON` (`0x9800`) = `0x701`, period `3fff` (F M) |
| Factory words | locked: bit 9 of `FACT_CON` (`0x9944`) set (F); the ROM's copies are at `0x4fa4`–`0x4faf` | the same |
| PMIC | as after power-on: **the camera lives only while POWER is pressed** ([../camera/power.md](../camera/power.md#turning-on)) | as whatever ran before left it |
| Pins | those of the source still set; the others in their reset state, which was never read | as whatever ran before left them |
| PSRAM | not started ([ram.md](ram.md)) | as whatever ran before left it |
| USB | off | connected as `1908:3319`; the program should detach before it changes the clock |

**"Whatever ran before"** is nothing at all on a camera whose flash and card hold no header: then the loader's column is the ROM's for the supplies, the pins and the PSRAM. On a camera sent to the loader by its
original firmware ([programs.md](programs.md#1-over-usb-by-the-bootroms-loader)) the supplies are on, the PSRAM runs, the screen's and the sensors' pins are routed, the on-chip RAM below `0x2000` holds that
firmware's first piece, the UART is on with its output on no pin (PA7 is a plain pin again, for the LED: [uart.md](uart.md#on-this-camera); F), and **PA9, the printer's strobe, is high** (M).

Registers were never read at power-on before the ROM runs. **A program should set all it relies on.**

### Which way was it started?

There is no register that says so. What can be looked at:

| Question | Look at |
|---|---|
| Are the supplies on? (no: first start after power-on) | PMIC registers `0x40` (bits 1, 2, 4) and `0x58` (bit 3) |
| Did a program run since the chip was reset? | anything that program sets and the ROM does not, such as bit 5 of `PWR_CON0` (`0x8868`) (the sensors' supply) or a pin's bit in `GPIOA_USE` (`0x8380`) |
| From the loader or the flash? | PLL1: `PLL1_CON` (`0x8858`) = `0x1623` and `PLL1_RATE` (`0x885c`) = `0b71b000` is the loader's 96 MHz |
| By the clock's alarm? | `PMIC_CON` (`0x88e0`) bit 1, before turning the supplies on (whether it survives is an [open question](../open-questions.md)) |

A watchdog reset and a power-on cannot be told apart by a known bit; the supplies stay on through the first.

## The USB loader

The ROM's USB mode, `1908:3319`, name `BLDR v1.00`, a disk that takes a command of its own to read memory, write memory and call an address: [programs.md](programs.md#1-over-usb-by-the-bootroms-loader). It
restarts the camera a few seconds after the last USB traffic (M). A camera gets there when neither flash nor card has a header, or when a program jumps there:

1. Files closed, peripherals stopped, USB detached (clear bit 6 of `USB0_POWER` (`0xa004`)), 100 ms.
2. Clear bits 1, 2, 14 of `CPU_SR` (`0x0018`), bit 15 of `PIC_IE` (`0x4800`), bits 0, 2, 18, 19 of `USBPHY_CON` (`0x9840`); set bit 3 of `USB1_04` (`0xd804`).
3. PLL1 back to 96 MHz ([clocks-power.md](clocks-power.md#pll1-the-cpus-clock)).
4. Data cache written back, both caches off.
5. **Stack in on-chip RAM**: `0x4f6c`. With a stack in the PSRAM the loader did not come up (M): it changes the clock, and the PSRAM does not answer meanwhile (I).
6. Jump to `0x10385c`.

(M: the loader comes up this way from a program in the PSRAM.) The loader does not touch the PSRAM or the supplies: what the program had started stays.

### Example

A program hands the camera back to the loader. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, and its routine `set_clock`, which lies in one block of 32 bytes of the instruction cache.

```
#   1: here: files closed, peripherals stopped
    clrb    USB0_POWER, USB0_POWER_SOFTCONN #    USB detached
    wait    100
    clrb    CPU_SR, CPU_SR_IE50 | CPU_SR_IE80 | CPU_SR_VBEN # 2: bits 1, 2 and 14
    clrb    PIC_IE, PIC_IE_USB0
    clrb    USBPHY_CON, 0x000c0005  #    bits 0, 2, 18, 19
    setb    USB1_04, 8
    li      r5, 0x0b71b000          # 3: PLL1 back to 96 MHz
    l.addi  r6, r0, 0x1623
    l.jal   set_clock
#   4: here: every range the program stored to, written back from the data cache (cpu.md)
    clrb    DCACHE_CON, DCACHE_CON_EN #    both caches off
    clrb    ICACHE_CON, ICACHE_CON_EN
    li      r1, 0x4f6c              # 5: the stack in on-chip RAM
    li      r3, 0x0010385c          # 6
    l.jr    r3
```

Run in an emulator of this camera: its clock went back to 96 MHz and the CPU came to `0x10385c` with
the registers as written; the emulator stops there, it has no loader behind that entry for a program
started in RAM.
**Run on the camera**: the loader answered on USB.

## Routines of the ROM

They are fixed in the chip, so they can be called. Arguments as read in the code; none was tried unless said M. None stands in for knowing the hardware: what each writes is in [bootrom.md](bootrom.md).

| Address | What | Known |
|---|---|---|
| `0x10385c` | USB loader; does not return | M |
| `0x100478` | look for a header with the reading routine given, load, enter; returns 6 if there is none | F |
| `0x102620` | the loader's routine that moves the data of a command ([programs.md](programs.md#1-over-usb-by-the-bootroms-loader)). It reads the hidden KiB as zeros like everybody else | M |
| `0x103d94` | set up a RAM chip of another kind (`0x98c0`…): **not this camera's** | F |
| `0x103b90`, `0x103c08` | PMIC: read, write a byte | F |
| `0x1044d8` | set PLLs from a record; its waits are counted on the stack | F |
| `0x10494c` | write registers from a table at r3: register, value; or register + 1, bits to clear, bits to set; ended by 0 | F |
| `0x1001c4` | sets the flash key given in r3 ([spi-flash.md](spi-flash.md#the-key)) | M |
| `0x100300` | start all over, as at power-on | M |

**Do not enter** `0x100054`, `0x100070` or `0x100074` (they return from an exception that was not taken and stop the camera), nor clear bits 0 and 1 of `CLK_CON0` (`0x8848`) as the start-up does while running on PLL1: the camera freezes until it is
switched off or its reset button is pressed (M).

## Traps

- After a start over USB the program runs at 96 MHz with an old instruction cache: two reasons for "works from the flash, not over USB" and the other way round.
- A program entered by the ROM that returns hands the ROM its next step: 6 goes on to the next source, and in the end to the USB loader.

**Sources.** [The hidden KiB of the ROM, worked out on a camera](../../../re/bootrom-hidden.md) and [its listing](../../../re/bootrom-hidden/listing.txt); [the first piece of the cameras as sold](../../../re/bootstrap.md); [a program's start from the flash compared with the original firmware's](../../../re/cold-start.md); [the updater of the original firmware](../../../re/stock-updater.md).
