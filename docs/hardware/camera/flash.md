# The flash chip

2 MiB of SPI NOR flash, the one memory that keeps its contents without power, and where the BootROM looks first for a program. The controller that talks to it:
[soc/spi-flash.md](../soc/spi-flash.md).

| | |
|---|---|
| Chip | Zbit ZB25VQ16, identity `5e 40 15`; other cameras of the same model have a Puya P25Q16H, `85 60 15` (M: both read from cameras). Same size and commands |
| Size | `0x200000` bytes; addresses of three bytes |
| Erased state | all bits 1 (`ff`). Programming can only clear bits; setting one needs an erase |
| Erase | by sectors of 4 KiB, blocks of 64 KiB, or the whole chip |
| Program | by pages of 256 bytes: one command must not cross a multiple of 256 |
| Pins | clock and data PA8, PA11; chip select PA10, low to select ([board.md](board.md#pin-table)) |

The size and the page are the public data sheets' (G); the identity says 2 MiB by its last byte, `0x15`.

## Commands

Each is one run from chip select low to chip select high: the command byte, then what the table says ([how to send bytes](../soc/spi-flash.md#one-command)).

| Byte | Command | Then | Known |
|---|---|---|---|
| `9f` | identity (JEDEC ID) | read 3 bytes | M |
| `0x03` | read | 3 address bytes, highest first; read as many bytes as wanted | M |
| `0x05` | status | read 1 byte: bit 0 busy, bit 1 writes allowed | M |
| `0x35` | second status | read 1 byte | M |
| `0x06` | allow a write | nothing. Needed before each erase or program; the chip forgets it after one | M |
| `0x02` | program | 3 address bytes, then 1 to 256 bytes within one page | M |
| `0x20` | erase 4 KiB | 3 address bytes | M |
| `d8` | erase 64 KiB | 3 address bytes | F, G |
| `c7` | erase all | nothing | F, G |

### Example

16 bytes read from address `0x000000`, the header's first, to the RAM at `0x02100000`. It takes as given r0 = 0, a stack, the macros of [the start-up of the examples](../soc/programs.md#the-start-up-of-the-examples), and the controller set up with the routines
`flash_send` and `flash_receive` of [the example of soc/spi-flash.md](../soc/spi-flash.md#example). **Reading only: a command that erases or programs is left out on purpose.**

```
    clrb    SPI0_CON, SPI0_CON_DESEL # chip select low: the command begins
    l.addi  r3, r0, 0x03            # read
    l.jal   flash_send
    l.addi  r3, r0, 0x00            # the address, three bytes, highest first
    l.jal   flash_send
    l.addi  r3, r0, 0x00
    l.jal   flash_send
    l.addi  r3, r0, 0x00
    l.jal   flash_send
    li      r7, 0x02100000
    l.addi  r8, r0, 16
1:  l.jal   flash_receive           # as many bytes as wanted
    l.sb    0(r7), r3
    l.addi  r7, r7, 1
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    1b
    setb    SPI0_CON, SPI0_CON_DESEL # chip select high: the command ends
```

Run in an emulator of this camera, with the image of a camera's flash: the 16 bytes were the image's
first, `BLDR` at offset 4 among them.
**Run on the camera**: the same, `BLDR` at offset 4 of the 16 bytes.

**To change a sector**: `0x06`; check bit 1 of the status; `0x20` with its address; read the status until bit 0 is 0 (tens of milliseconds; give it a second at least). Then for each page: `0x06`, `0x02` with address and bytes, wait for bit 0.
Read back and compare. 86 sectors erased, programmed and read back took 6.7 s (M). Bits can be cleared without an erase: four bytes were changed that way, and 16 test pages (M).

**Nothing here should make anyone write the flash of a camera without its owner's word.** Keep a full read-out first. A power cut or a mistake in the first sectors leaves a camera that starts nothing, and whose
only way back is the USB loader, which the ROM reaches only if the flash has no valid header left.

## What a flash must hold

Only this, for the camera to start a program from it (F, [soc/boot.md](../soc/boot.md#the-header)):

| Where | What |
|---|---|
| sector 0 (`0x000`–`0x1ff`) | the header: `BLDR`, where the program is, where it goes, and optionally code to run before the load |
| any whole sectors of 512 bytes after it | the program, in one piece; and, if the program is for the PSRAM, a first piece for the on-chip RAM that [starts the PSRAM](../soc/ram.md) |

Everything else is the program's to lay out: the ROM reads nothing more, there is no table of contents, no partition and no file system that the hardware knows. No checksum of the program is checked unless the header
asks for it.

A program started this way is the first to run after power-on: it must do [all of what a program needs](../soc/overview.md#what-a-program-needs), the supplies first.

## Traps

- Sector erases wear the flash (the data sheets give 100,000 for a sector, G): keep data that changes often on the card.
- A read-out of a used camera may hold someone's photos.
- **A camera that still has its original firmware** replaces its whole flash by a file named `DestBin.bin` found in the root of the card at power-on, with no check: never leave one there.
- A flash with a valid header always wins over the card ([soc/boot.md](../soc/boot.md#the-roms-sources)): a camera cannot be started from a card to repair its flash.

**Sources.** [What the flash of the cameras as sold holds](../../../re/stock-flash.md); [the chip's identity in the original firmware](../../../re/flash-id.md); [replacing the contents](../../../re/flash-replacement.md); [the updater](../../../re/stock-updater.md).
