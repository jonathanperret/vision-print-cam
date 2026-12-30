# CPU

An OpenRISC CPU with the 32-bit integer instructions (ORBIS32), little endian. **It is not a standard one**: what differs from the public
[OpenRISC 1000 manual](https://raw.githubusercontent.com/openrisc/doc/master/openrisc-arch-1.4-rev0.pdf) is in the table below. Unless a line says otherwise, this page is measured on the camera (**M**).

## What differs from the manual

| | Manual | Here |
|---|---|---|
| Delay slot after a jump | yes | **none**: the instruction behind a jump that is taken is not run ([how to assemble for it](programs.md#building-code-for-this-cpu)) |
| Byte order | big endian by default | little endian, instructions too |
| Unaligned load or store | exception | **skipped without a word**: the register keeps its value, memory too |
| `l.sys`, `l.trap`, floating point | exception | skipped without a word |
| Division by zero | range exception, if enabled | result 0, overflow bit set |
| Status register | `CPU_11` (`0x0011`) | `CPU_SR` (`0x0018`) |
| Return address of an exception | `CPU_20` (`0x0020`) | `CPU_EPC` (`0x0040`); `CPU_20` reads 0 |
| Saved status register | `CPU_EPC` | none found: `l.rfe` restores what it must by itself |
| Vectors | `0x100` apart | `0x10` apart, so four instructions each |
| Timer, interrupt controller | their own registers | others: [interrupts.md](interrupts.md), [timers.md](timers.md) |

## Registers

32 registers, r0 to r31. r0 is 0 by convention only: a program's first instructions clear it (G). The compilers' use of the others (G; F: this camera's code follows it):

| Register | Use | Kept by a function that is called |
|---|---|---|
| r0 | 0 | |
| r1 | stack pointer, grows down | yes |
| r2 | frame pointer | yes |
| r3–r8 | first six arguments | no |
| r9 | return address, set by `l.jal` | no |
| r10 | thread pointer | yes |
| r11, r12 | result, its high half | no |
| r13, r15, r17 … r31 (odd) | scratch | no |
| r14, r16, r18 … r30 (even) | | yes |

### Status register `0x0018`

| Bit | Meaning | Known |
|---|---|---|
| 1 | interrupts on vector `0x50` allowed | M |
| 2 | interrupts on vector `0x80` allowed | M |
| 7, 15 | read as 1 in a program started by the loader | M, meaning ? |
| 9 | compare flag, set by `l.sf…`, read by `l.bf`, `l.bnf`, `l.cmov` | M |
| 10 | carry. Left alone by `and`, `sll`, `mul`, `div`, `lwz`, `sfeq` | M |
| 11 | overflow, set by signed add, subtract, multiply and by a division by zero | M |
| 14 | 1: vectors at the base in register `CPU_VBASE` (`0x0050`); 0: the BootROM's | M |

Writing the register writes the flag and the carry too: read, change and write back must not stand between a compare and its branch.

## Instructions

Present and right: all of ORBIS32 that compilers use, and `l.ff1`, `l.fl1`, `l.ext*`, `l.ror`, `l.rori`, `l.cmov`, `l.mulu`, `l.muli`, `l.mac`, `l.maci`, `l.msb`, `l.muld`, `l.macrc`, `l.lwa`, `l.swa`. `l.msync`, `l.psync` and
`l.csync` are accepted. Shifts use the low 5 bits of the amount.

The only instruction found that is refused is `l.adrp`: exception `0x70`, its address in `CPU_EPC` (`0x0040`). The unused opcode `0x3f` is skipped like `l.sys`; other unused ones were not tried.

An immediate of `l.addi` and of loads and stores is signed; that of `l.andi` and `l.ori` is not, so a constant is built with `l.movhi` and `l.ori` (G).

### Timing

In cycles, 6.94 ns each at 144 MHz and 10.4 ns at 96 MHz, with code in the instruction cache or in on-chip RAM.

| Instruction | Cycles |
|---|---|
| arithmetic, logic, shift, compare, `l.movhi`, `l.nop` | 1 |
| multiply, divide | 16, whatever the numbers |
| jump, branch taken | 4 |
| branch not taken | 1 |
| call and return (`l.jal` + `l.jr r9`) | 8 |
| `l.mfspr`, `l.mtspr` | 1 to 2; the status register 1, a timer 2 |
| load or store, in the cache or on chip | 1, then the memory is busy for 2 more cycles (1 after a store to on-chip RAM) |
| load whose value the next instructions use | the value is there 3 cycles after the load |
| load or store that misses the cache | about 41; 68 if the line it replaces was changed |
| jump that misses the cache | about 43 |

So work placed after a load or a store, that does not touch memory or the loaded value, costs nothing. An empty loop of three instructions takes 6 cycles.

| Memory, words one after the other | MB/s |
|---|---|
| read from RAM, not in the cache | 45 |
| write to RAM, not in the cache | 32 |
| copy inside the RAM | 19 by words, 11 by bytes |
| on-chip RAM or cache, read / write | 184 / 266 (cache write 184) |

A picture being sent to the screen costs the CPU 3 % of its memory speed. With the sensor running: not measured.

## Caches

Two, 8 KiB each, lines of 16 bytes, 2 ways: addresses 4 KiB apart share a place, and a third one throws out the first. A store that misses loads the line first; changed lines are written back when
they are replaced. On-chip RAM is not cached: it is as fast. Which addresses are cached besides the PSRAM is not known in full.

| Register | Data cache | Known |
|---|---|---|
| `DCACHE_CON` (`0x1800`) | bit 0 on. Turned off it keeps its lines, the changed ones too: the CPU sees the RAM while it is off, and them again once it is on | F, M |
| `DCACHE_LEN` (`0x181c`) | number of lines of 16 bytes, less one, at most 255; written before each command below | F |
| `DCACHE_WBADR` (`0x180c`) | address: write changed lines back, keep them (clean) | F, I |
| `DCACHE_WBINVADR` (`0x1814`) | address: write changed lines back, then invalidate them (clean and invalidate) | F, I |
| `DCACHE_08` (`0x1808`) | `0x02000000`, the RAM's first address, before turning on: **empties the cache, and changed lines are lost**, whether the cache is on or off | F, M |
| `DCACHE_04` (`0x1804`) | address: one more of the same form; it may invalidate without writing back | ? |
| `DCACHE_10` (`0x1810`) | written `ffffffff` once at the start of the cameras as sold, after the data cache is on; what it does is not known | F, ? |

| Register | Instruction cache | Known |
|---|---|---|
| `ICACHE_CON` (`0x2000`) | bit 0 on | M |
| `ICACHE_INV` (`0x2008`) | 0, while the cache is off, empties it | M |

**To turn the data cache on** (F, the order of the cameras as sold; M: programs that do the second and third step when they find it off run):

1. clear bit 0 of `DCACHE_CON` (`0x1800`) (it is off after a reset; the step costs nothing);
2. `DCACHE_08` (`0x1808`) = `0x02000000`;
3. set bit 0 of `DCACHE_CON`.

**Only when it is off since the reset.** Step 2 throws away what the program has stored and the RAM
does
not have yet: of 1024 words stored just before it, none was left, neither in the RAM nor for the CPU
(M).
A program that finds the cache on leaves it so, or writes its changed lines back first.

**To turn the instruction cache on**: clear bit 0 of `ICACHE_CON` (`0x2000`), write 0 to `ICACHE_INV` (`0x2008`), set bit 0 of `ICACHE_CON` (F, M): the same as emptying it, below.

**A range command** (`DCACHE_WBADR` (`0x180c`), `DCACHE_WBINVADR` (`0x1814`)): write the number of lines less one to `DCACHE_LEN` (`0x181c`), then the address to the command's register; at most 256 lines, 4096 bytes, for one command, so a longer range is
done in pieces. **With the cache off it does nothing** (M, `DCACHE_WBADR`). For a range from a to
a + n, not aligned: lines less one = ((a + n) − (a & ~`f`) − 1) >> 4. **Nothing is waited for**: the
command is over when the next instruction runs, as far as anything shows (F: the
cameras as sold write the next piece's command, or start the DMA, in the very next instructions, with no wait and no bit to look at; M: programs that do the same have their data right). No register is known that says a
command is still going on. On-chip addresses need none: they are not cached.

**After writing code**, or loading a program: write the data cache back over it, then clear bit 0 of `ICACHE_CON` (`0x2000`), write 0 to `ICACHE_INV` (`0x2008`), set the bit again. Off and on alone never worked in 15 tries; this always did (M).

```
l.ori   r3, r0, 0x2000
l.mfspr r4, r3, 0          # control
l.andi  r5, r4, 0xfffe
l.mtspr r3, r5, 0          # off
l.mtspr r0, r0, ICACHE_INV # empty
l.mtspr r3, r4, 0          # as it was
```

### Example

Both caches on, and a range written back. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros. The range is from the address in r5, r6 bytes long, of any length.

```
    clrb    ICACHE_CON, ICACHE_CON_EN # the instruction cache: off, emptied, on
    wr      ICACHE_INV, 0
    setb    ICACHE_CON, ICACHE_CON_EN
    clrb    DCACHE_CON, DCACHE_CON_EN # the data cache: off, emptied (changed lines are lost), on
    wr      DCACHE_08, 0x02000000
    setb    DCACHE_CON, DCACHE_CON_EN

    l.add   r6, r5, r6              # the range's end
    l.addi  r4, r0, -16
    l.and   r5, r5, r4              # whole lines: from the address & ~f
1:  l.sub   r3, r6, r5              # bytes left; 4096 at most in one command
    l.sfleui r3, 4096
    l.bf    2f
    l.addi  r3, r0, 4096
2:  l.addi  r3, r3, -1
    l.srli  r3, r3, 4               # lines less one
    l.mtspr r0, r3, DCACHE_LEN
    l.mtspr r0, r5, DCACHE_WBADR    # write back and keep. DCACHE_WBINVADR here: write back, then invalidate
    l.addi  r5, r5, 4096
    l.sfltu r5, r6
    l.bf    1b
```

Run in an emulator of this camera, which keeps count of what the caches hold: the 2500 words stored
from an address 8 past a line's start were all in the RAM afterwards; without the loop 2046 of them
were not. With `DCACHE_WBINVADR` (`0x1814`) the same.
**Run on the camera**: all 2500 too, with either register; without the loop 2042 of them were
missing.

### Caches and DMA

No peripheral sees the caches (M).

- **A peripheral reads memory** (screen, sound, writing a card): write the range back first (`DCACHE_WBADR`, `0x180c`).
- **A peripheral writes memory** (sensor, card, JPEG): invalidate the range **before** it starts, so that no changed line is written over the new data later, and **again after** it is done, before the CPU
  looks. The buffer must be whole lines, aligned to 16 bytes, or its neighbours are lost.

## Exceptions

The vectors are 16 bytes each, from the base in register `CPU_VBASE` (`0x0050`) when bit 14 of `CPU_SR` (`0x0018`) is set, else from `0x100000`, in the BootROM. Their numbers are the manual's divided by 16.

| Vector | Name in the manual | Seen here |
|---|---|---|
| `0x00`, `0x10` | reset | a reset starts the chip at `0x100010`, the BootROM's vector, whatever the base (F) |
| `0x20` | bus error | after reading register 1 or 3, at the next instruction (M); not after every number without a register ([memory-map.md](memory-map.md)) |
| `0x30`, `0x40` | page faults | `0x30` during a reset by the watchdog (I): its handler decides how soon the reset comes ([clocks-power.md](clocks-power.md#watchdog), M) |
| `0x50` | timer | **interrupts**, see [interrupts.md](interrupts.md) (M) |
| `0x60` | alignment | never: unaligned accesses are skipped (M) |
| `0x70` | illegal instruction | `l.adrp` (M) |
| `0x80` | external interrupt | **interrupts** (M) |
| `0x90`–`0xe0` | TLB misses, range, system call, floating point, trap | never |

**A handler for `0x20` or `0x70`.** `CPU_EPC` (`0x0040`) holds the address of the instruction that could not be run (M for `0x70`, with `l.adrp`): `l.rfe` as it stands would run it again, so **add 4 to `CPU_EPC` to go past it**.
For `0x20` after a read of register 1 or 3, the exception comes at the instruction after the read (M); whether `CPU_EPC` then names that instruction or the next was not written down.
`l.rfe` jumps to `CPU_EPC` and gives back the enable bits, the flag and the carry. Nothing is put on the stack and r1 is the program's. **Save every register the handler changes**, r9 included if it calls anything:
it is not known whether the hardware gives any back for these vectors as it does for [vector `0x80`](interrupts.md#what-happens), and saving them all is right in either case.
Interrupts ([interrupts.md](interrupts.md)) differ: there `CPU_EPC` is the next instruction and nothing is added.

**Things that stop the CPU for good**, until the watchdog resets it: a load from an address where there is nothing (`0x7ffffff0` tried), a jump to an unaligned address.

## Waiting, and using less power

**Nothing is known that stops the CPU until an interrupt.** The manual's power management register
(`0x4000`) does nothing here: each of its 32 bits was written with an interrupt due 50 ms later, the
CPU went on at once every time, and the register reads 0 (M). This camera's original firmware has no
such instruction either (F). Programs wait in loops. See
[clocks-power.md, "Using less power"](clocks-power.md#using-less-power).

## Traps for the unwary

- **An unaligned access does nothing and says nothing.** A structure read from a file at an odd offset must be read byte by byte.
- A branch written for a CPU with delay slots executes one instruction too few or too many: check the assembler's option. Code made for the standard CPU often has an `l.nop` behind each jump, which hides the difference.
- A program that dies by `l.trap` does not: it goes on.
- Printed timings hold for 144 MHz; a program started over USB runs at 96 MHz until it sets the clock, and everything takes one and a half times as long. The printer's pulses are counted in CPU loops.

**Sources.** [Measurements of the CPU](../../../re/cpu.md); [of the interrupts](../../../re/interrupts.md).
