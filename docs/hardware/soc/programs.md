# Building a program and getting it into the camera

No tool of this project is needed for either. A program is bytes at an address and an entry; this page says how to make the bytes with a stock assembler, and the three ways the
chip can be given them: over USB by the BootROM's loader, from a memory card, from the flash.

## Building code for this CPU

The CPU is an OpenRISC with two changes that matter to a tool: **little endian**, and **no delay slots** ([cpu.md](cpu.md#what-differs-from-the-manual)). Public OpenRISC tools
are for the standard CPU: big endian, with delay slots.

**With GNU binutils as distributions have them** (2.42 of `or1k-elf`; tried on a computer: the bytes that come out are the ones wanted. Code built this way was run in an emulator, not yet on a camera):

- `.nodelay` at the top of each source: branches and calls are then computed with no delay slot.
- The assembler writes big endian only: it takes neither `-EL` nor a `.little`. So assemble and link big endian, and **turn each word of four bytes round** when the bytes are taken out
  of the linked file.
- What is turned round must be made of whole words: instructions, and data written with `.word`. Text and other bytes must not be turned: put them in a section of their own.
  Data of 16 bits (`.short`) comes out wrong either way; write it as bytes.

```
    .nodelay
    .section .text
    .global _start
_start:
    l.movhi r3, hi(text)
    l.ori   r3, r3, lo(text)      # address of the text
    ...
    .section .words, "a"          # 32-bit values
limit: .word 0x023fffff
    .section .bytes, "a"          # bytes as they are
text: .ascii "hello\n"
```

**Traps of the GNU tools** (seen with binutils 2.42):

- `l.ori` and `l.andi` take 16 bits, and **the assembler cuts a longer constant to its low 16 bits without a word**: `l.ori r3,r3,0x01000000` assembles as `l.ori r3,r3,0`. Build a 32-bit constant with `l.movhi` and
  `l.ori`, or with `hi()` and `lo()`, and set or clear a high bit through a second register.
- `l.andi` extends its 16 bits with zeros, so it always clears the upper half of the register: to clear a bit and keep the rest, load the mask into a register and use `l.and`.
- `or1k-elf-ld -Ttext` reads its number as hexadecimal, with or without `0x`.

```
or1k-elf-as -o p.o p.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.words=0x02001000 --section-start=.bytes=0x02002000 -o p.elf p.o
or1k-elf-objcopy -O binary -j .text  --reverse-bytes=4 p.elf code.bin      # to 0x02000000
or1k-elf-objcopy -O binary -j .words --reverse-bytes=4 p.elf words.bin     # to 0x02001000
or1k-elf-objcopy -O binary -j .bytes                   p.elf bytes.bin     # to 0x02002000
```

A section given to `--reverse-bytes=4` must be a multiple of 4 bytes long: end it with `.balign 4`. To read code back, turn the words of a dump round the same way and disassemble
it as big endian (`or1k-elf-objdump -D -b binary -m or1k -EB`); the delay slots the listing implies are not there.

**With a compiler**: it has to be one built for a little-endian OpenRISC without delay slots, which the public ports are not; its output is then loaded as it is. Nothing more is said
of it here: the hardware does not depend on the tool.

**Where to put a program.** Anywhere in the 4 MiB of the [RAM chip](ram.md) once it runs, `0x02000000` by custom; or in the on-chip RAM, below `0x4800` if the BootROM is to load it
([memory-map.md](memory-map.md#on-chip-ram)). The entry must be a multiple of 4.

## 1. Over USB, by the BootROM's loader

Nothing is written to the flash; the program is gone at power-off. The loader is the BootROM's last source ([boot.md](boot.md#the-roms-sources)): a camera reaches it when neither its
flash nor its card holds a header, or when a program [jumps to it](boot.md#the-usb-loader).

It shows as a USB disk, `1908:3319`, "BLDR v1.00", that reports no medium, and takes one command of its own through the ordinary bulk-only transport of USB disks (a command block of
31 bytes with `USBC`, data, a status block of 13 bytes with `USBS`). The command has 16 bytes; its numbers are **little endian**:

| Byte | What |
|---|---|
| 0 | `cb` |
| 1–4 | f: `00102620`, the ROM's routine that moves data |
| 5–8 | a: the address in the camera |
| 9–12 | b: a routine to call, or `ffffffff` for none |
| 13–15 | `ff ff ff` |

| To | Send |
|---|---|
| read memory | direction in, the length wanted, b = `ffffffff`: the bytes from a |
| write memory | direction out, the data, b = `ffffffff`: stored from a. 512 bytes a command is what was used |
| start a program | direction in, length 16, a = where it was loaded, b = its entry. The ROM calls b(a, 16, bytes 13–16) **before** it would send the 16 bytes, so the answer never comes if the program does not return |

(F for the command, [bootrom.md](bootrom.md#usb-loader); M: programs are loaded this way, read back and compared before the start.) There is no check of any address: a write
over the loader's own stack and variables, at the top of the on-chip RAM, stops it.

- **The loader restarts the chip a few seconds after the last USB traffic** (M): keep talking to it, a read will do, and do not stop half-way.
- The program is entered at 96 MHz, on the loader's stack in on-chip RAM, with the loader's interrupt still allowed and USB attached
  ([boot.md](boot.md#state-when-a-program-starts)). It should take USB down before it changes the clock.
- The RAM chip runs only if something started it since the last reset. On a camera whose flash holds nothing, nothing has: load a first piece to the on-chip RAM (below `0x4000`),
  which [starts it](ram.md) and returns to the loader, then load the rest.
- Do not ask the loader for USB string 3: it passes the ROM's check and has no entry in its table.

**A camera as sold** starts its original firmware from the flash and never reaches the loader by itself. That firmware, when it shows as a disk (`0219:3280`, with a card it accepts
in the slot), takes a disk command whose first byte is `da` (16 bytes, the rest `ff`) and goes to the loader, the RAM chip running and the supplies on (M). It sends no status for
that command.

## 2. From a memory card

The BootROM looks at a card when the flash holds no valid header ([boot.md](boot.md#the-roms-sources)); **with a valid flash it never does** (M). Sector 0 of the card, or the
first sector of one of its partitions, holds the [header](boot.md#the-header); the program follows in whole sectors of 512 bytes, counted from the header's sector.

The ROM loads straight to the address in the header, so a program for `0x02000000` needs the RAM chip started first, by [code that the header carries](boot.md#code-before-the-load);
one that fits in on-chip RAM needs nothing. Read in the ROM's code (F); **not seen on a camera**, since none has had its flash emptied.

## 3. From the flash

The same header at offset 0 of the flash, the program in sectors after it ([../camera/flash.md](../camera/flash.md#what-a-flash-must-hold)). This is what runs at every
power-on, so it must also [keep the camera on](../camera/power.md#turning-on).

**Writing the flash can leave a camera that no longer starts.** Read the whole flash out and keep it first; do not write without the owner's word; make sure that the new contents
still give a way to the USB loader ([../camera/board.md](../camera/board.md#what-must-not-be-done)).

## A file for a program

For keeping programs in files, and for a program that loads another one from a card, this project uses a plain ELF file. It is a convention of software, not of the chip; any loader
may read it.

- ELF, 32 bits, little endian, machine OpenRISC (92), type executable, no symbols.
- Right after the ELF header (52 bytes): the program headers, then one note, which is the first program header's (`PT_NOTE`). All of this lies in the first 512 bytes.
- The other program headers, 1 to 8 of them, are `PT_LOAD`: pieces by rising address and rising place in the file, without overlap. `p_filesz` bytes come from the file, the rest up
  to `p_memsz` is cleared; `p_paddr` equals `p_vaddr`. Nothing else is loaded or cleared.
- **Every piece lies in the RAM chip**, `0x02000000` to `0x023fffff`, all of its `p_memsz` included. A file linked for on-chip RAM (a boot image's first part, for one) is not a program file: it goes in a
  [boot image](#2-from-a-memory-card) instead.
- A piece's place in the file and its address are equal modulo 512, so that whole sectors of a card go straight to their place.
- `e_entry` is a multiple of 4 and lies in the part of a piece that comes from the file.
- The note: name `VPCAM`, type 1, 48 bytes: format version (1, four bytes), board (16 bytes, `vision-211646` and zeros), a build number as text (24 bytes, zeros after it), CRC-32.
  The CRC-32 (zlib's) is of all the bytes from the start of the file up to it, then of the `p_filesz` bytes of each piece in order.

**Sources.** [The ways into a camera as sold](../../../re/usb-entry.md); [what was tried of the BootROM](../../../re/bootrom-hidden.md).
