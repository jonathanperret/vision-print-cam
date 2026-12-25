# What the camera's CPU does: results of 2026-12-23

Measured on the camera by `cputests` build `ccfdae4ab7ca2083`, one job per list (`run.py --single`). 144 MHz, both caches on. The program was in C and
is no longer here: `c-programs/cputests/` in Git, up to commit `66027d4`.
"The emulator" below is `emu/` as it was that day.

## Behaviour (`values`, `optional`, `faults`)

| What | On the camera |
|---|---|
| Unaligned `l.lwz`, `l.lhz`, `l.lhs`, `l.sw`, `l.sh` | **skipped, silently**: a load leaves the register as it was, a store writes nothing; 1 cycle; no exception. Cached and on-chip alike |
| `l.div`, `l.divu` by zero | result 0, overflow bit set, no exception |
| Overflow | SPR `0x18` bit 11 (`0x800`) is set by signed overflow in add, subtract, multiply, and by division by zero |
| Carry | bit 10; left alone by `and`, `sll`, `mul`, `div`, `lwz`, `sfeq` |
| Shifts | only the low 5 bits of the amount count, in the register and the immediate forms |
| `l.sys`, `l.trap`, opcode `0x3f`, `lf.add.s` | **skipped, silently** (tried with our own handlers on the vectors: no exception) |
| `l.adrp` (opcode `0x02`) | illegal instruction: exception `0x70`, its address in SPR `0x40`. The only instruction tried that raises one |
| Present, results right | `l.ff1`, `l.fl1`, `l.ext*`, `l.ror`, `l.rori`, `l.cmov`, `l.mulu`, `l.muli`, `l.mac`, `l.maci`, `l.msb`, `l.muld`, `l.macrc`, `l.lwa`, `l.swa`; `l.msync`, `l.psync`, `l.csync` are accepted |
| Load from `0x7ffffff0` (nothing there); jump to an unaligned address | **the CPU stops answering** and the camera restarts a few seconds later (probably its watchdog) |

## Instruction cache: how to make the CPU see new code

At start the program writes new code at an address it has just run, 15 times for each way:

| Way | New code run? |
|---|---|
| nothing | no, never |
| SPR `0x2000` bit 0 off, then on | **no, never** |
| off, **`0x2008` = 0**, on (as the stock firmware at `0x02027384`, and the SDK) | yes, always |
| running 64 KB of other code | yes, always |

The build before this one (`3b4f8539b27991d2`) used the second way: it hung at "code size, 2K", and the watchdog restarted the camera. The builds of
`irqtests` run that day used it too.

This applies to a program's own start too (2026-12-24, camera). The stock firmware leaves the instruction cache on; a program launched from it starts with
lines of stock code at addresses it occupies, and builds hung at most starts until the start-up code turned both caches off and emptied the instruction
cache (`startup.S` of the SDK). One build, launched from the stock firmware, one launch at a time, 15:26 to 15:33, with one thing put away by a few
instructions in front of its own start (`tools/bootmarks.py clean --only`): instruction cache 3 of 3 started; interrupts 0 of 3; data cache 0 of 3;
nothing 0 of 3. The same build with the new start-up code: 3 of 3. Started from a running program of ours, which has the caches off when it hands
over, it always started (6 of 6).

## Caches

Two of 8 KB, one for data and one for code; 16-byte lines, 2 ways. A miss costs about 41 cycles in all for a load or a store (stores load the line first),
43 for a jump; 68 when the line it replaces had been written to.

`0x1814` (lines less one in `0x181c`, then the address) **writes changed lines back before it drops them** (inferred, 2026-12-24, emulator with
`--cache-contents`): the stock firmware draws its menu with the CPU and does only this on the buffer (`0x020155b4`, `0x0201f6d0`) before the screen's DMA reads
it. If changes were lost there, the menu would have stripes; the camera's has none. So after a DMA has written to memory, a line the program
had changed there would overwrite it: drop the range before the DMA too, as our drivers and the stock ones do. What is left for `0x1804`, whose
routine (`0x020274c0`) nothing calls, is to drop without writing back; not tried.

## The BootROM's first KiB, and the memory copy channels

Read on the camera on 2026-12-24 with `romread` (in Git up to `f384c67`; run by the session that had the camera). The ROM's first KiB, `0x100000..0x1003ff`, gives
zeros by loads, data cache on or off, while the second KiB is as in the dump. The chip's memory copy channels (`0x8900`, `0x8910`, `0x8920`) do not
read the ROM at all: not done after 10 ms, nothing written. So we know no way to read the hidden KiB.

From RAM to RAM, channels 0 and 1 copied 2 KiB right as `romread` drove them; channel 2 did not. After the copies that did not end, no program launched next
found the card, until a watchdog restart; that a stuck channel is the reason is a guess. Nothing of ours uses the channels: whoever starts to must
not leave a copy unfinished, nor give one the ROM as its source.

## Speed

A load or store takes 1 cycle itself, then keeps the memory busy while the CPU goes on: 3 cycles in all from the start of the access (on-chip RAM: 2, but
3 from one load to the next), about 41 after a cache miss. Only the next load or store, or an instruction that reads the loaded value (3 cycles after the
load, on-chip RAM too), waits. So work placed between two misses is free. The emulator follows this rule and gives every line below within 6 %, but for
reading timer register `0x9834` (2 cycles, 1 there).

C9, the check of that rule, was run without the empty loop as reference: take 0.37 off each of its lines. Its first line is the stock firmware's delay loop: 12
cycles, as `printer1` measured on 2026-12-20. C4 is C2 while a frame goes to the screen: 3 % slower at most.

```
C1  clock check, timer divided by 1: 114254 cycles, 144.00 MHz against the 32768 Hz clock
C1  clock check, timer divided by 2: 114254 cycles, 144.00 MHz against the 32768 Hz clock
C1  clock check, timer divided by 4: 114256 cycles, 144.00 MHz against the 32768 Hz clock
C1  clock check, timer divided by 8: 114256 cycles, 144.00 MHz against the 32768 Hz clock
C1     6.005 cycles  empty loop  (whole loop: addi, sfnei, bf taken)
C1     1.000 cycles  nop
C1     1.000 cycles  nop, 16 times
C1     1.000 cycles  nop, code in on-chip RAM
C1     6.000 cycles  empty loop, code in on-chip RAM  (whole loop: addi, sfnei, bf taken)
C1     1.000 cycles  movhi
C1     1.000 cycles  addi, each needs the one before
C1     1.000 cycles  add, independent
C1     1.000 cycles  or
C1     1.000 cycles  sll
C1     1.000 cycles  slli
C1     1.000 cycles  srai, chained
C1     1.000 cycles  sfeq
C1    16.000 cycles  mul, independent
C1    16.000 cycles  mul, chained
C1    16.000 cycles  muli
C1    16.000 cycles  div 0 / 7
C1    16.000 cycles  div 100 / 7
C1    16.000 cycles  div 7fffffff / 3
C1    16.000 cycles  div 7fffffff / 7ffffffe
C1    16.000 cycles  div -100 / 7
C1    16.000 cycles  divu ffffffff / 3
C1     2.937 cycles  lwz, cached
C1     2.937 cycles  lwz chained (address from the load before), cached
C1     4.000 cycles  lwz + add using it, cached
C1     4.000 cycles  lwz + nop + add using it, cached
C1     2.968 cycles  lwz + add not using it, cached
C1     2.937 cycles  lbz, cached
C1     2.938 cycles  lhs, cached
C1     2.937 cycles  sw, cached
C1     2.937 cycles  sb, cached
C1     5.938 cycles  sw + lwz of the same word, cached
C1     2.969 cycles  sw + nop, cached
C1     2.938 cycles  lwz, on-chip
C1     2.937 cycles  lwz chained (address from the load before), on-chip
C1     4.000 cycles  lwz + add using it, on-chip
C1     4.000 cycles  lwz + nop + add using it, on-chip
C1     2.969 cycles  lwz + add not using it, on-chip
C1     2.937 cycles  lbz, on-chip
C1     2.938 cycles  lhs, on-chip
C1     1.969 cycles  sw, on-chip
C1     1.969 cycles  sb, on-chip
C1     3.969 cycles  sw + lwz of the same word, on-chip
C1     2.000 cycles  sw + nop, on-chip
C1     1.000 cycles  lwz, unaligned by 1, cached  [spread 119]
C1     4.000 cycles  j to the next instruction
C1     4.000 cycles  j over one nop
C1     4.000 cycles  bf taken
C1     1.000 cycles  bnf not taken
C1     5.000 cycles  xori, sfnei, bf taken every other time over a nop
C1     8.000 cycles  jal + jr r9 (call and return)
C1     1.000 cycles  mfspr 0x18
C1     2.000 cycles  mfspr 0x9834 (timer)
C1     1.000 cycles  mtspr 0x9828 (idle timer)
C2     12.69 cycles per word     45.4 MB/s  read, words, main RAM, 128K
C2     17.76 cycles per word     32.4 MB/s  write, words, main RAM, 128K
C2     29.71 cycles per word     19.4 MB/s  copy, words, main RAM, 128K
C2     54.55 cycles per word     10.6 MB/s  copy, bytes, main RAM, 32K
C2     40.95 cycles each  chained loads, 128K in random order, main RAM
C2      3.15 cycles each  chained loads, 1K, cached
C2     42.79 cycles each  jumps, 64K of code in random order
C2      1.22 cycles each  instructions only, in the instruction cache
C2      3.13 cycles per word    183.9 MB/s  read, words, on-chip RAM
C2      3.13 cycles per word    183.9 MB/s  read, words, main RAM, cached
C2      2.16 cycles per word    266.3 MB/s  write, words, on-chip RAM
C2      3.13 cycles per word    184.0 MB/s  write, words, main RAM, cached
C2     14.87 cycles per word     38.7 MB/s  copy, words, main RAM to on-chip RAM, 32K in pieces of 512
C3  data size (cycles each): 1K:3.1  2K:3.1  4K:3.1  6K:3.1  8K:3.2  12K:40.6  16K:40.9  24K:40.7  32K:40.9  64K:40.9  128K:40.9
C3  code size (cycles each): 1K:4.1  2K:4.1  4K:4.1  6K:4.1  8K:4.4  12K:30.0  16K:42.8  24K:42.8  32K:42.8  64K:42.8  128K:42.8
C3  data line (cycles each): 4:12.5  8:21.9  16:40.9  32:40.9  64:40.9  128:40.9
C3  code line (cycles each): 4:13.9  8:23.4  16:42.8  32:42.8  64:42.8  128:42.8
C3  data ways, addresses 512 apart (number:cycles each): 1:3.2  2:3.1  3:3.1  4:3.1  5:3.1  6:3.2  8:3.1  9:3.1  12:3.1  16:3.1
C3  data ways, addresses 1024 apart (number:cycles each): 1:3.1  2:3.2  3:3.1  4:3.1  5:3.2  6:3.1  8:3.1  9:15.7  12:40.9  16:40.9
C3  data ways, addresses 2048 apart (number:cycles each): 1:3.1  2:3.1  3:3.2  4:3.1  5:25.8  6:40.9  8:40.9  9:40.9  12:40.9  16:40.9
C3  data ways, addresses 4096 apart (number:cycles each): 1:3.1  2:3.2  3:40.9  4:40.9  5:40.9  6:40.9  8:40.9  9:40.9  12:40.9  16:40.9
C3  data ways, addresses 8192 apart (number:cycles each): 1:3.1  2:3.1  3:40.9  4:40.9  5:40.9  6:40.9  8:40.9  9:40.9  12:40.9  16:40.9
C3  data ways, addresses 16384 apart (number:cycles each): 1:3.1  2:3.1  3:40.9  4:40.9  5:40.9  6:40.9  8:40.9  9:40.9  12:40.9  16:40.9
C3  code ways, addresses 512 apart (number:cycles each): 1:10.0  2:7.0  3:6.0  4:5.5  5:5.2  6:5.0  8:4.8  9:4.7  12:4.5  16:9.2
C3  code ways, addresses 1024 apart (number:cycles each): 1:10.0  2:7.0  3:6.0  4:5.5  5:5.2  6:5.0  8:14.5  9:22.0  12:36.7  16:45.6
C3  code ways, addresses 2048 apart (number:cycles each): 1:10.0  2:7.0  3:6.0  4:25.0  5:36.3  6:43.8  8:48.4  9:47.7  12:46.5  16:45.6
C3  code ways, addresses 4096 apart (number:cycles each): 1:10.0  2:45.8  3:57.7  4:54.1  5:51.7  6:50.3  8:48.4  9:47.7  12:46.5  16:45.6
C3  code ways, addresses 8192 apart (number:cycles each): 1:87.5  2:65.6  3:57.7  4:54.1  5:51.7  6:50.3  8:48.4  9:47.8  12:46.5  16:45.6
C3  code ways, addresses 16384 apart (number:cycles each): 1:87.5  2:65.6  3:57.8  4:54.1  5:51.7  6:50.3  8:48.4  9:47.7  12:46.5  16:45.6
C3     41.26 cycles each  cold line: load
C3     46.84 cycles each  cold line with 40 instructions after: load
C3     41.25 cycles each  cold line: store
C3     46.84 cycles each  cold line with 40 instructions after: store
C3     44.74 cycles each  cold line: load, then load the next word
C3     85.01 cycles each  cold line with 40 instructions after: load, then load the next word
C3     44.76 cycles each  cold line: store, then load the next word
C3     85.01 cycles each  cold line with 40 instructions after: store, then load the next word
C3     50.91 cycles each  cold line: store all four words
C3     93.16 cycles each  cold line with 40 instructions after: store all four words
C3     44.74 cycles each  cold line: load the last word first, then the first
C3     85.08 cycles each  cold line with 40 instructions after: load the last word first, then the first
C3     41.27 cycles each  walk through 128K, lines stay clean
C3     67.88 cycles each  walk through 128K, every line dirtied
C4     13.05 cycles per word     44.1 MB/s  read, words, main RAM, 128K  most 1.00x; screen busy 10/10
C4     18.26 cycles per word     31.5 MB/s  write, words, main RAM, 128K  most 1.00x; screen busy 10/10
C4     30.63 cycles per word     18.8 MB/s  copy, words, main RAM, 128K  most 1.00x; screen busy 10/10
C4     55.84 cycles per word     10.3 MB/s  copy, bytes, main RAM, 32K  most 1.00x; screen busy 10/10
C4     42.17 cycles each  chained loads, 128K in random order, main RAM  most 1.00x; screen busy 10/10
C4      3.15 cycles each  chained loads, 1K, cached  most 1.00x; screen busy 10/10
C4     44.02 cycles each  jumps, 64K of code in random order  most 1.00x; screen busy 10/10
C4      1.22 cycles each  instructions only, in the instruction cache  most 1.01x; screen busy 10/10
C9    12.375 cycles  stock delay loop, cached
C9     8.250 cycles  lwz addi sfnei sw, cached
C9     8.375 cycles  sw bnf nop j, cached
C9     6.374 cycles  sw nop j, cached
C9     5.375 cycles  sw j, cached
C9     3.376 cycles  sw nop nop, cached
C9     5.376 cycles  sw nop nop nop nop, cached
C9     3.375 cycles  lwz nop nop, cached
C9     5.375 cycles  lwz j, cached
C9     6.251 cycles  lwz nop sw, cached
C9     6.250 cycles  sw nop lwz, cached
C9     6.251 cycles  sw nop sw, cached
C9     6.249 cycles  lwz sw, cached
C9    12.375 cycles  stock delay loop, on-chip
C9     7.312 cycles  lwz addi sfnei sw, on-chip
C9     8.375 cycles  sw bnf nop j, on-chip
C9     6.375 cycles  sw nop j, on-chip
C9     5.375 cycles  sw j, on-chip
C9     3.375 cycles  sw nop nop, on-chip
C9     5.375 cycles  sw nop nop nop nop, on-chip
C9     3.375 cycles  lwz nop nop, on-chip
C9     5.375 cycles  lwz j, on-chip
C9     4.312 cycles  lwz nop sw, on-chip
C9     4.312 cycles  sw nop lwz, on-chip
C9     4.312 cycles  sw nop sw, on-chip
C9     4.312 cycles  lwz sw, on-chip
```

## How it was measured

`run.py`, on the computer, assembled short pieces of code, wrote them into free RAM over the debug link and read the results back.
Time: timer 3 at the CPU's clock, before and after; the least of 5 runs, after one that fills the caches. Cycles per instruction come from the
difference between a loop run 300 and 100 times, less the same for an empty loop. For the faults, SPR `0x18` bit 14 was set first, so that our own handlers
were on the vectors (`interrupts.md`), and each job was sent alone, since some stop the camera.

Sets: C1 instructions, C2 memory, C3 caches, C4 memory while a frame goes to the screen, C5 odd cases, C6 instructions the stock firmware never uses, C7 faults,
C9 the rule for overlapping memory accesses. Not covered: memory speed while the image sensor's data come in.

## On-chip RAM: how much, and code in it

Measured on the camera on 2026-12-24 with a small program loaded in RAM (not kept):

- It goes from `0x0000` to `0x4fff`, 20 KB: every KB from `0x2000` holds what is written, none repeats a lower one, and `0x5000` does not hold it.
- Code there runs an instruction a cycle and leaves the code cache alone: 1536 `nop` run 200 times take 2166 us there, 2166 us in main RAM from the
  cache, and 4364 us when the two take turns, though together they are larger than the cache.
- Nothing of ours or of the hardware wrote in `0x400..0x1dff`, `0x2000..0x27ff` and `0x3500..0x4fff` in two seconds each, with the USB link and the
  keys served. Later, with code of Sunday Drive and Windup Post at `0x3500..0x4fff` compared with what was put there (camera, 2026-12-25): the same
  after a printed postcard, and after a picture taken with the selfie lens, then 90 s of play with sound (not tried: the front lens, the card). Known users: the exception vectors below `0x400`; the card's long replies at `0x2000`; the
  SDK's trace ring `0x2800`, boot marks `0x2f00` and crash records `0x3000..0x34ff`; the BootROM loader's stack, down from `0x4f6c`, before a program starts, and its variables from `0x4f74`: our games stop at `0x4cff`.
- Code written to main RAM and run at once, even after `apx_dma_clean`, was part of two builds that stopped; not looked into.
