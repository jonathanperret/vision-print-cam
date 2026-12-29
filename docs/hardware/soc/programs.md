# Building a program and getting it into the camera

No tool of this project is needed for either. A program is bytes at an address and an entry; this page says how to make the bytes with a stock assembler, and the three ways the
chip can be given them: over USB by the BootROM's loader, from a memory card, from the flash.

## Building code for this CPU

The CPU is an OpenRISC with two changes that matter to a tool: **little endian**, and **no delay slots** ([cpu.md](cpu.md#what-differs-from-the-manual)). Public OpenRISC tools
are for the standard CPU: big endian, with delay slots.
The instructions are those of the public [OpenRISC 1000 manual](https://raw.githubusercontent.com/openrisc/doc/master/openrisc-arch-1.4-rev0.pdf) (G); a peripheral's register is read with `l.mfspr` and
written with `l.mtspr` ([memory-map.md](memory-map.md#registers)).

**With GNU binutils as distributions have them** (2.42 of `or1k-elf`, which Debian and Ubuntu have as the package `binutils-or1k-elf`: `apt-get update`, then `apt-get install binutils-or1k-elf`; tried on a computer: the bytes that come out are the ones wanted. Code built this way was run in an emulator, not yet on a camera):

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
- The 16 bits of a compare with a constant are **sign-extended, in the unsigned compares too** (G, and seen): `l.sfleui r5, 0xa838` compares with `ffffa838` and is always true. Use it for constants below `0x8000`;
  for the others, which is every register's number from `0x8000` up, put the constant in a register and use `l.sfleu`.
- `or1k-elf-ld -Ttext` reads its number as hexadecimal, with or without `0x`.

```
or1k-elf-as -I . -o p.o p.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.words=0x02001000 --section-start=.bytes=0x02002000 -o p.elf p.o
or1k-elf-objcopy -O binary -j .text  --reverse-bytes=4 p.elf code.bin      # to 0x02000000
or1k-elf-objcopy -O binary -j .words --reverse-bytes=4 p.elf words.bin     # to 0x02001000
or1k-elf-objcopy -O binary -j .bytes                   p.elf bytes.bin     # to 0x02002000
```

**The names of the registers** come from one file, [jt5295.inc](jt5295.inc): a line `.equ NAME, number` for each register and each of its named fields and values ([how they are made](../README.md#names), [the fields](fields.md)). A program takes them in with `.include "jt5295.inc"`; `-I` tells the assembler the folder the file is in (here the program's own). A name is a number and nothing more: `l.mfspr r3, r0, UART0_STA` and `l.mfspr r3, r0, 0x908c` assemble to the same word, and a field's name is its mask, as subject to the traps above as the number it stands for.

A section given to `--reverse-bytes=4` must be a multiple of 4 bytes long: end it with `.balign 4`. To read code back, turn the words of a dump round the same way and disassemble
it as big endian (`or1k-elf-objdump -D -b binary -m or1k -EB`); the delay slots the listing implies are not there.

**With a compiler**: it has to be one built for a little-endian OpenRISC without delay slots, which the public ports are not; its output is then loaded as it is. Nothing more is said
of it here: the hardware does not depend on the tool.

**Where to put a program.** Anywhere in the 4 MiB of the [PSRAM](ram.md) once it runs, `0x02000000` by custom; or in the on-chip RAM, below `0x4800` if the BootROM is to load it
([memory-map.md](memory-map.md#on-chip-ram)). The entry must be a multiple of 4.

## A first program

**What a program finds.** Three things hold whoever started it ([boot.md](boot.md#state-when-a-program-starts)), and each stops a first program that ignores it:

- **The watchdog is already running**, with 1.8 s to go at most: the BootROM starts it and nothing stops it (F; M for a program started by the loader). A program that does not feed it or stop it within that time is
  restarted with the chip, without a word ([clocks-power.md](clocks-power.md#watchdog)).
- **The CPU's clock is not 144 MHz.** Over USB a program is entered at **96 MHz** (M); from the flash or a card at a slow rate that is not known, unless the header's code set the clock (F). Every divider
  and period in these pages is CPU clock / something: a value given for 144 MHz gives two thirds of the rate wanted until the program [sets the clock](clocks-power.md#pll1-the-cpus-clock). At 96 MHz take two thirds of it:
  the UART's divider for 115200 is 96,000,000 / 115200 − 1 = 832, not 1249.
- r0 is not 0 by itself, and r1 is the stack of whoever came before.

The steps a real program needs, in order, with the caches, the supplies and this camera's printer pin: [overview.md](overview.md#what-a-program-needs). The program below does the least of them.

**The program.** It clears r0, sets a stack, turns interrupts off, [takes the CPU's clock from the loader's 96 MHz to 144 MHz](clocks-power.md#pll1-the-cpus-clock), sets the UART up for 115200 and sends a line twice a second, feeding the watchdog each time. It is for a start over USB with the
PSRAM running ([below](#1-over-usb-by-the-bootroms-loader)): its code is at `0x02000000`, its text at `0x02001000`, its entry `0x02000000`. Without the change of clock the divider would be 832 and the pause `0x0080`.

```
    .nodelay
    .include "jt5295.inc"                   # the names of the registers and of their fields
    .section .text
    .global _start
_start:
    l.movhi r0, 0                 # r0 = 0: nothing else makes it so
    l.movhi r1, 0x0240            # stack: the top of the PSRAM, 0x02400000
    l.mfspr r3, r0, CPU_SR        # interrupts off: clear bits 1 and 2
    l.addi  r4, r0, ~(CPU_SR_IE50 | CPU_SR_IE80)  # the mask fffffff9, in a register
    l.and   r3, r3, r4
    l.mtspr r0, r3, CPU_SR
    l.jal   feed

    l.mfspr r3, r0, ICACHE_CON    # the instruction cache: off, emptied, on
    l.addi  r4, r0, ~ICACHE_CON_EN  # the mask fffffffe
    l.and   r3, r3, r4
    l.mtspr r0, r3, ICACHE_CON
    l.mtspr r0, r0, ICACHE_INV
    l.ori   r3, r3, ICACHE_CON_EN
    l.mtspr r0, r3, ICACHE_CON
    l.mfspr r3, r0, USB0_POWER    # USB let go: clear bit 6
    l.addi  r4, r0, ~USB0_POWER_SOFTCONN  # the mask ffffffbf
    l.and   r3, r3, r4
    l.mtspr r0, r3, USB0_POWER
    l.addi  r3, r0, 0x721         # timer 0 runs
    l.mtspr r0, r3, TMR0_CON
    l.addi  r3, r0, 0x3fff
    l.mtspr r0, r3, TMR0_PR
    l.movhi r5, hi(PLL1_RATE_F144M)  # the CPU's clock: entered at 96 MHz, from here on 144 MHz
    l.ori   r5, r5, lo(PLL1_RATE_F144M)
    l.addi  r6, r0, PLL1_CON_F144M
    l.jal   clock

    l.mfspr r3, r0, PMUX_CON0     # UART output on PA7: bits 9:5 = 6, 4:0 = 0
    l.addi  r4, r0, ~(PMUX_CON0_UARTTX | PMUX_CON0_UARTRX)  # the mask fffffc00
    l.and   r3, r3, r4
    l.ori   r3, r3, PMUX_CON0_UARTTX_PA7
    l.mtspr r0, r3, PMUX_CON0
    l.mfspr r3, r0, GPIOA_FEN     # PA7 is the peripheral's: set bit 7
    l.ori   r3, r3, 0x0080
    l.mtspr r0, r3, GPIOA_FEN
    l.mfspr r3, r0, GPIOA_DIR     # clear bit 7
    l.addi  r4, r0, -129          # the mask ffffff7f
    l.and   r3, r3, r4
    l.mtspr r0, r3, GPIOA_DIR
    l.addi  r3, r0, 1249          # divider: 144,000,000 / 115200 - 1
    l.mtspr r0, r3, UART0_BAUD
    l.mfspr r3, r0, UART0_STA     # set bits 5:4
    l.ori   r3, r3, 0x0030
    l.mtspr r0, r3, UART0_STA
    l.mfspr r3, r0, UART0_CON     # on: set bit 4
    l.ori   r3, r3, UART0_CON_EN
    l.mtspr r0, r3, UART0_CON

again:
    l.movhi r5, hi(text)
    l.ori   r5, r5, lo(text)
next:
    l.lbz   r3, 0(r5)             # the next byte of the text; 0 ends it
    l.sfeqi r3, 0
    l.bf    pause
    l.mtspr r0, r3, UART0_DATA    # send it
sent:
    l.mfspr r4, r0, UART0_STA     # wait for bit 1: it is sent
    l.andi  r4, r4, UART0_STA_TX
    l.sfeqi r4, 0
    l.bf    sent
    l.addi  r4, r0, UART0_STA_CLRTX  # acknowledge
    l.mtspr r0, r4, UART0_STA
    l.addi  r5, r5, 1
    l.j     next

pause:
    l.movhi r6, 0x00c0            # 12,582,912 turns of 6 cycles: about half a second
turn:
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    turn
    l.jal   feed                  # well within the watchdog's 1.8 s
    l.j     again

feed:
    l.movhi r3, hi(WDT_CON_FEED | 5)  # WDT_CON = 0x50005: 1.8 s more
    l.ori   r3, r3, lo(WDT_CON_FEED | 5)
    l.mtspr r0, r3, WDT_CON
    l.jr    r9

    .balignl 32, 0x15000000       # l.nop: the next seven instructions in one block of 32 bytes
clock:
    l.mtspr r0, r5, PLL1_RATE
    l.mtspr r0, r6, PLL1_CON
    l.addi  r4, r0, 500           # the PSRAM does not answer meanwhile
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9

    .section .bytes, "a"          # bytes as they are
text: .asciz "hello from the camera\r\n"
```

```
or1k-elf-as -I . -o first.o first.S
or1k-elf-ld -Ttext=0x02000000 --section-start=.bytes=0x02001000 -o first.elf first.o
or1k-elf-objcopy -O binary -j .text  --reverse-bytes=4 first.elf code.bin     # 320 bytes, to 0x02000000
or1k-elf-objcopy -O binary -j .bytes                   first.elf bytes.bin    # 24 bytes, to 0x02001000
```

Built with these commands (binutils 2.42) and run in an emulator of this camera, started as the loader starts a program: the line came every 0.52 s, and with the feeding taken out of the loop the watchdog ended the
program after 1.80 s.
**Run on the camera**, ended after five lines: it sent them and the blue LED, on the same pin,
flickered. Nobody has read the UART's output there: [uart.md](uart.md#on-this-camera).
 The emulator computes the UART's rate from the divider and the clock (115200 baud here) and says so when it is far from 115200, but shows the text all the same:
look for that line.

**In an emulator, or after another program, do every step all the same.** A program put into RAM and started, by an emulator or by the loader on a camera that ran other code first, may find part of a set-up already done:
pins routed, a clock gate open, the screen's panel awake. What it finds depends on who came before, and nothing of it is there after power-on. So a step left out can go unnoticed; these two programs leave none out of what they use,
and a program made from them should not either.

**A second program: a picture.** The same kind of program for the screen, with macros for the register writes, subroutines and tables, complete from the entry to a lit picture of colour bars:
[../camera/screen.md, "The program"](../camera/screen.md#the-program). Built and run the same way.

## The start-up of the examples

The pages of this reference end their steps with a short **example** in assembler: a fragment, not a program. Each one stands for the place marked at the end of the start-up below, and uses its
macros (`li`, `la`, `wr`, `setb`, `clrb`, `field`, `wait`) and its routine `delay`. A line above each example says what else it takes as given. The macros use r3 and r4, `delay` r3 and r4, calls r9.

**The examples are written for the CPU at 144 MHz**, the clock of the camera in use; each page's text has the formula and the value for another clock. A program started over USB is entered at 96 MHz: this start-up
[changes the clock](clocks-power.md#pll1-the-cpus-clock) before anything that divides it is set up. A program that leaves the change out takes the 96 MHz values, and 16000 in place of 24000 in `delay`.

```
# The start-up of the examples. For a start over USB, with the PSRAM running. Code at 0x02000000.
# It leaves r0 = 0, a stack, interrupts off, the watchdog fed, PA9 low, both caches on, the CPU at 144 MHz.
    .nodelay
    .include "jt5295.inc"                   # the names of the registers and of their fields
    .macro li reg, value                    # a 32-bit constant
    l.movhi \reg, ((\value) >> 16) & 0xffff
    l.ori   \reg, \reg, (\value) & 0xffff
    .endm
    .macro la reg, label                    # the address of a label
    l.movhi \reg, hi(\label)
    l.ori   \reg, \reg, lo(\label)
    .endm
    .macro wr number, value                 # register = value
    li      r3, \value
    l.mtspr r0, r3, \number
    .endm
    .macro setb number, mask                # set bits of a register
    l.mfspr r3, r0, \number
    li      r4, \mask
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro clrb number, mask                # clear bits of a register
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro field number, mask, value        # the bits of mask in a register = value, in one write
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    li      r4, \value
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro wait ms                          # wait so many milliseconds, 1 to 32767
    l.addi  r3, r0, \ms
    l.jal   delay
    .endm

    .section .text
    .global _start
_start:
# soc/overview.md, "What a program needs": r0, stack, interrupts off, watchdog
    l.movhi r0, 0
    l.movhi r1, 0x0240                      # stack: the top of the PSRAM, 0x02400000
    clrb    CPU_SR, CPU_SR_IE50 | CPU_SR_IE80
    wr      WDT_CON, WDT_CON_FEED | 5
# camera/board.md, "What must not be done": PA9 low, an output, before any other pin
    clrb    GPIOA, 0x200                    # soc/gpio.md, "A pin of the program's": the level first
    setb    GPIOA_USE, 0x200
    clrb    GPIOA_FEN, 0x200
    clrb    GPIOA_140, 0x200
    clrb    GPIOA_DIR, 0x200                # output
    clrb    GPIOA_FORCEH, 0x200
    clrb    GPIOA_FORCEL, 0x200
# soc/cpu.md, "Caches": the instruction cache emptied and on, the data cache on
    clrb    ICACHE_CON, ICACHE_CON_EN
    wr      ICACHE_INV, 0
    setb    ICACHE_CON, ICACHE_CON_EN
    clrb    DCACHE_CON, DCACHE_CON_EN
    wr      DCACHE_08, 0x02000000
    setb    DCACHE_CON, DCACHE_CON_EN
# THE CPU'S CLOCK TO 144 MHz (soc/clocks-power.md, "PLL1"). The program is entered at 96 MHz; from here on 144 MHz.
# USB let go, timer 0 running, then the switch
    clrb    USB0_POWER, USB0_POWER_SOFTCONN # soc/usb.md: bit 6 of USB0_POWER
    wr      TMR0_CON, 0x721
    wr      TMR0_PR, 0x3fff
    li      r5, PLL1_RATE_F144M
    l.addi  r6, r0, PLL1_CON_F144M
    l.jal   set_clock
    l.j     main

    .balignl 32, 0x15000000                 # l.nop: the next seven instructions in one block of 32 bytes
set_clock:
    l.mtspr r0, r5, PLL1_RATE
    l.mtspr r0, r6, PLL1_CON
    l.addi  r4, r0, 500
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9

# r3 milliseconds at 144 MHz: 24000 turns of 6 cycles each. Feeds the watchdog every millisecond.
delay:
    l.sfeqi r3, 0
    l.bf    delay_done
    li      r4, 0x50005
    l.mtspr r0, r4, WDT_CON
    l.addi  r4, r0, 24000
delay_turn:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    delay_turn
    l.addi  r3, r3, -1
    l.j     delay
delay_done:
    l.jr    r9

main:
# an example goes here
```

Built as the first program is, with no `.bytes` section (`or1k-elf-ld -Ttext=0x02000000`). Run in an emulator of this camera with each example in turn: the clock went to 144 MHz, and `wait 100` took 100.0 ms.
**Run on the camera**: the same, 100.0 ms by timer 0, so the change of clock holds with the PSRAM in
use.

**What "Run on the camera" means below an example**: assembled from the page as it stands, behind
this
start-up, loaded over USB and seen to do what is said there. Each was started after another program
had
run since the last reset, whose set-up may still have been in the registers: a step that only a chip
just reset needs could be missing from an example without having shown.
An example that ends is followed by nothing here: end a program with a loop that feeds the watchdog, or stop the watchdog (`wr 0x880c, 0x5500`).

## 1. Over USB, by the BootROM's loader

Nothing is written to the flash; the program is gone at power-off. The loader is the BootROM's last source ([boot.md](boot.md#the-roms-sources)): a camera reaches it when neither its
flash nor its card holds a header, or when a program [jumps to it](boot.md#the-usb-loader).

It shows as a USB disk, `1908:3319`, "BLDR v1.00", that reports no medium, and takes one command of its own through the ordinary bulk-only transport of USB disks (a command block of
31 bytes with `USBC`, data, a status block of 13 bytes with `USBS`). The command has 16 bytes; its numbers are **little endian**:

| Byte | What |
|---|---|
| 0 | `cb` |
| 1–4 | f: `0x00102620`, the ROM's routine that moves data |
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
- The PSRAM runs only if something started it since the last reset. On a camera whose flash holds nothing, nothing has: load a first piece to the on-chip RAM (below `0x4000`),
  which [starts it](ram.md) and returns to the loader, then load the rest.
- Do not ask the loader for USB string 3: it passes the ROM's check and has no entry in its table.

**A camera as sold** starts its original firmware from the flash and never reaches the loader by itself. That firmware, when it shows as a disk (`0219:3280`, with a card it accepts
in the slot), takes a disk command whose first byte is `da` (16 bytes, the rest `ff`) and goes to the loader, the PSRAM running and the supplies on (M). It sends no status for
that command.

## 2. From a memory card

The BootROM looks at a card when the flash holds no valid header ([boot.md](boot.md#the-roms-sources)); **with a valid flash it never does** (M). Sector 0 of the card, or the
first sector of one of its partitions, holds the [header](boot.md#the-header); the program follows in whole sectors of 512 bytes, counted from the header's sector.

The ROM loads straight to the address in the header, so a program for `0x02000000` needs the PSRAM started first, by [code that the header carries](boot.md#code-before-the-load);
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
- **Every piece lies in the PSRAM**, `0x02000000` to `0x023fffff`, all of its `p_memsz` included. A file linked for on-chip RAM (a boot image's first part, for one) is not a program file: it goes in a
  [boot image](#2-from-a-memory-card) instead.
- A piece's place in the file and its address are equal modulo 512, so that whole sectors of a card go straight to their place.
- `e_entry` is a multiple of 4 and lies in the part of a piece that comes from the file.
- The note: name `VPCAM`, type 1, 48 bytes: format version (1, four bytes), board (16 bytes, `vision-211646` and zeros), a build number as text (24 bytes, zeros after it), CRC-32.
  The CRC-32 (zlib's) is of all the bytes from the start of the file up to it, then of the `p_filesz` bytes of each piece in order.

**Sources.** [The ways into a camera as sold](../../../re/usb-entry.md); [what was tried of the BootROM](../../../re/bootrom-hidden.md).
