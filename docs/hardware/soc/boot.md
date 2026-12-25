# Starting up

## In short

1. Power on or reset. The CPU starts in the BootROM, in a part that cannot be read but was worked out (`0x100300`).
2. The ROM tries its sources in turn: **flash twice, flash on other pins, SD card, then USB**, where it stays.
3. A source is good if it holds a **header** with `BLDR`. The ROM loads what the header says and jumps to it.
4. From the flash of this camera: a bootstrap of 8 KiB in on-chip RAM sets the clock and starts the RAM chip, then the application is loaded to `0x02000000` and called.

Sources: [re/bootrom-hidden.md](../../../re/bootrom-hidden.md) (M for the order, seen one instruction at a time), the ROM's code from `0x100400` on (F). [listing.txt](../../../re/bootrom-hidden/listing.txt) is the hidden KiB.

## The ROM's sources

A table of nine at `0x106234`, walked from the last to the first (F). The first word of a turn is the state of three pins: bit 1 always, bit 2 PE10, bit 3 PA3, sampled only if bit 15 of `0x8878` and bit 0 of
`0x8808` are set (`0x103d30`); else 0. On this camera it was 0, so 9 to 6 were passed over (M).

| # | Routine | When | Source |
|---|---|---|---|
| 9 | `0x103364` | pins 2 | clocked port, register `0x8804`: words of 16 bits to on-chip RAM from 0, then a jump to `0x10` |
| 8, 7 | `0x103484`, `0x1035e4` | pins 6, 10 | second SPI: a length of two bytes, data to on-chip RAM, a jump to `0x10` |
| 6 | `0x103730` | pins 14 | UART: sends `S`, waits for `:` |
| 5, 4 | `0x1037bc` | always | flash on PA8, PA10, PA11 |
| 3 | `0x1037f8` | always | flash with chip select PA9 |
| 2 | `0x103834` | always | SD card, one data line |
| 1 | `0x10385c` | always | USB loader; there is nothing before it, so it stays |

**A valid flash always wins over the card** (M, by a restart and by a power-on, 2026-12-24). A flash or card without a header gives the turn to the next source (F, `0x1006d4`). A card started that way was seen in the emulator only.

## The header

At the start of the flash or card, or of a partition of the card; if the first byte is `eb` (the jump of a FAT boot sector) the ROM goes on behind it (F, `0x100478`). Offsets from its start, with this camera's stock values:

| Offset | Size | What | Stock |
|---|---|---|---|
| `0x002` | 2 | `0002` | `0002` |
| `0x004` | 4 | `BLDR` | |
| `0x009` | 1 | number of 16-byte steps before the fields below, less one | 1, so they are at `0x20` |
| `0x00a` | 1 | flags: 0 call the code at `0x4c` first; 1 the third part of the key is in the header (`0x1005f4`); 2 **no** sum over the sector (else its bytes must add up to 0); 7 the program is read with the key (`0x100688`–`0x1006ac`) | `05` |
| `0x020` | 4 | address to load to | `02000000` |
| `0x024` | 4 | first sector, from the header | `11` (17, flash `0x2200`) |
| `0x028` | 4 | number of sectors of 512 bytes | `3e2` (994) |
| `0x02c` | 4 | address to enter (`0x10070c`) | `00000000`, the bootstrap in on-chip RAM |
| `0x030` | 4 | its low half is compared with the CRC-16 of what was loaded; from the flash a mismatch counts only if bit 7 of the byte at `0x039` is set, from a card never (`0x1006e8`, `0x101f24`); also the second part of the key | `01234567` |
| `0x034`, `0x038`, `0x03c` | 4 each | with flag 1: XORed together, the third part of the key | |
| `0x038`–`0x04b` | | settings for the source: divider of the flash clock at `0x40` (goes to `0x924c`), of the card's (to `0x9888`) | `5` at `0x40` |
| `0x04c` | | code called before loading, if flag 0 | clock and RAM chip |
| `0x1fe` | 2 | `55 aa` | |

The stock header has **no check of the application**: a damaged one is started.

**The key** of a program stored scrambled ([what it does](spi-flash.md#the-key)) is the first sector (`0x024`) XOR the word at `0x030` XOR a third part (F, `0x100c00`): from the header with flag 1, else the first factory word XOR `5e0651f1`. The card uses the same header and makes the same calls; whether the chip changes what comes from a card is unknown.
If the result is 0, `5e0651f1` is the key. The header itself is never scrambled. The sequence starts again at each call of the reading routine and goes on through all its sectors (F, `0x101278`).
**It hangs on one word of the hidden KiB**, `0x10017c`: only as `l.andi r4,r4,3`, not as first listed, is the key ever set, and that is not yet checked on the camera. With it, scrambled images start from the flash
in the emulator, with the third part from either place, and not with another key ([bootrom-hidden.md](../../../re/bootrom-hidden.md#how-a-scrambled-program-starts)). Flags 1 and 7 were not tried on a camera.

## The bootstrap in the flash

Flash `0x200`–`0x21ff`, copied to on-chip RAM from 0 (F; addresses are on-chip ones). It belongs to the stock firmware, but any program in the flash can keep it.

| At | What |
|---|---|
| `0x0000` | vectors |
| `0x0760` | vector base 0, bit 14 of `0x0018`, UART on PA7 at 115200, `0x88dc` = `60` |
| `0x0850` | 32 kHz oscillator on, timer 0 counts it; waited for |
| `0x0904` | pins of the RAM chip (`0x8280`, `0x8288`) |
| `0x15f4` | PLL1 to 144 MHz, PLL2, reset of the RAM controller |
| `0x0e30`, `0x0f00` | timing of the RAM chip, by writing and reading all of it: **what was in the RAM is lost** |
| `0x0300` | keeps the ROM's stack page at `0x1e6c`, calls the application at `0x02000418` |
| `0x0384` | if the application returns: the ROM's stack back, return to the ROM, which goes to USB |

## State when a program starts

There is no single one: it depends on who started the program. Values read or worked out; blank: not known.

| | From the flash, after the bootstrap | Over USB, by the loader | From a program of ours |
|---|---|---|---|
| CPU clock | 144 MHz (F) | 96 MHz (M) | 144 MHz |
| Stack r1 | `0x023ffffc`, in the RAM chip (F) | in on-chip RAM, below `0x4f6c` (F) | the kernel's |
| Return address r9 | back to the ROM (F) | the loader | |
| `0x0018` | bit 14 set (F) | `00008082`: interrupts of vector `0x50` on (M) | |
| Vectors | bootstrap's, at 0 | BootROM's, bit 14 clear (M) | |
| Caches | off (I) | off (I); **but the instruction cache keeps the stock firmware's code** if that ran before (M) | off (M) |
| Watchdog | stopped, `5500` (F) | running, fed by the loader until then with time 5 (F) | running |
| `0x4800` | | `00808000`: lines 15 and 23 (M, after the stock firmware) | |
| Timer 0 | runs, `0x9800` = `701`, period `3fff` (F) | `701` or `721` (M) | `721` |
| Power chip | supplies as after a power-off: **the camera lives only while POWER is pressed** ([../camera/power.md](../camera/power.md)) | as the stock firmware left them: on | on |
| Pins | reset state, unknown | as the stock firmware left them: PA9 **high** (M) | |
| RAM | test pattern of the bootstrap | what was there; the program's file | |
| USB | off | connected as `1908:3319` | off |

Registers were never read at power-on before the ROM runs. **A program should set all it relies on.** What ours set after a start from the flash, compared with the stock firmware: [re/cold-start.md](../../../re/cold-start.md) (emulator only).

### Which way was it started?

There is no register that says so. What our start-up looks at ([cold.rs](../../../rust-sdk/jt5295/src/cold.rs)):

| Question | Look at |
|---|---|
| Are the supplies on? (no: first start after power-on) | power chip registers `40` (bits 1, 2, 4) and `58` (bit 3) |
| Did a program run since the chip was reset? | `0x8868` bit 5 and `0x8380` bit 9 |
| From the loader or the flash? | PLL1: `0x8858` = `1623` 96 MHz, `1123` 144 MHz |
| By the clock's alarm? | `0x88e0` bit 1, before turning the supplies on (whether it survives is an [open question](../open-questions.md)) |

A watchdog reset and a power-on cannot be told apart by a known bit; the supplies stay on through the first.

## The USB loader

The ROM's USB mode, `1908:3319`, name `BLDR v1.00`, a disk that takes a few commands of its own: read memory, write memory, call an address ([ramlaunch.py](../../../tools/ramlaunch.py) uses them). It restarts the camera a few seconds after the last
USB traffic (M). How to get there: a camera without a valid flash and card; the stock firmware's command `0xDA`; or a program that jumps there:

1. Files closed, blocks stopped, USB detached (clear bit 6 of `0xa004`), 100 ms.
2. Clear bits 1, 2, 14 of `0x0018`, bit 15 of `0x4800`, bits 0, 2, 18, 19 of `0x9840`; set bit 3 of `0xd804` (as the stock firmware, `0x0203c1cc`).
3. PLL1 back to 96 MHz.
4. Data cache written back, both caches off.
5. **Stack in on-chip RAM**: the one the program was given, or `0x4f6c`. With a stack in the RAM chip the loader did not come up (M, 2026-12-25): it changes the clock, and the RAM chip does not answer meanwhile (I).
6. Jump to `0x10385c`.

Code: [end.rs](../../../rust-sdk/jt5295/src/end.rs). From a program in the RAM this works; from one started from the flash, step 5 was corrected since and not tried again on the camera.

## Routines of the ROM

They are fixed in the chip, so they can be called. No program of ours does, but for the loader's entry. Arguments as read in the code; none was tried unless said.

| Address | What | Known |
|---|---|---|
| `0x10385c` | USB loader; does not return | M |
| `0x100478` | look for a header with the reading routine given, load, enter; returns 6 if there is none | F |
| `0x102620` | read helper: gives a word of memory. Reads the hidden KiB as zeros like everybody else | M |
| `0x103d94` | set up a RAM chip from a record (`0x98c0`…) | F |
| `0x103b90`, `0x103c08` | power chip: read, write a byte | F |
| `0x1044d8` | set PLLs from a record; its waits are counted on the stack | F |
| `0x10494c` | write registers from a table at r3: register, value; or register + 1, bits to clear, bits to set; ended by 0 | F |
| `0x1001c4` | sets the flash key given in r3 ([spi-flash.md](spi-flash.md#the-key)) | M |
| `0x100300` | start all over, as at power-on | M |

**Do not enter** `0x100054`, `0x100070` or `0x100074` (they return from an exception that was not taken and stop the camera), nor clear bits 0 and 1 of `0x8848` and `0x8850` as the start-up does while running on PLL1: the camera freezes until it is
switched off or its reset button is pressed (M).

## Traps

- After a start over USB the program runs at 96 MHz with an old instruction cache: two reasons for "works from the flash, not over USB" and the other way round.
- A file named `DestBin.bin` in the root of a card makes the **stock firmware** erase the whole flash at power-on and program the file, with no check
  ([stock-updater.md](../../../re/stock-updater.md)). Never put one there.
