# Interrupts and CPU registers: what is known

2026-12-23, cloud session. Static reading of `dumps/stock-flash.bin` and `dumps/bootrom.bin`, compared with the public
[OpenRISC 1000 Architecture Manual 1.4](https://raw.githubusercontent.com/openrisc/doc/master/openrisc-arch-1.4-rev0.pdf). **The first
interrupts handled by an image of ours on the camera are those of `c-programs/irqtests/`, on 2026-12-23.** The tests that would settle the open points are in `../CAMERA-TESTS.md`.

## Compared with the OpenRISC manual

| | Manual | This chip | Read where |
|---|---|---|---|
| Vector spacing | `0x100` | `0x10` | vendor table, flash `0x220..`, copied to SRAM `0x20..`; SDK `research/spi-boot-recovery.md` |
| Vector base | EVBAR, SR bit 14 EPH | SPR `0x50` = base, SPR `0x18` bit 14 set = use it; clear = the BootROM's vectors | stock bootstrap SRAM `0x760..0x788` (writes 0, sets the bit); cleared again before the loader is started, `0x020417ec`. Confirmed on the camera: without it the first interrupt stopped the camera, with it our slots at `0x50` and `0x80` are used |
| Tick timer vector | `0x500` | `0x50`, used as a general interrupt entry | dispatcher `0x02027010` |
| External interrupt vector | `0x800` | `0x80` | dispatcher `0x02026f30` |
| Enable bits | SR (`0x11`) bit 1 TEE, bit 2 IEE | SPR `0x18` bits 1 and 2 | stock `0x02027a84`, `0x02027a94` and others; BootROM `0x2160` (bit 1 only) |
| EPCR0, ESR0 | `0x20`, `0x40` | **the return address is in SPR `0x40`; `0x20` reads 0** | camera (irqtests); both stubs save and restore the two |
| Compare flag, carry | in SR, so saved in ESR and restored by `l.rfe` | still in `0x18` inside the handler; `l.rfe` gives them back. Where the chip keeps them is not known | camera (irqtests) |

**SPR `0x18` is the status register** (camera, 2026-12-23): bits 9 and 10 read as the compare flag and the carry, and writing it sets them (code that
changes the enable bits by read-modify-write around a compare must mind that). Read `00008082` in an image started by the loader: bit 1 on, bit 14 off.

## Interrupt controller

| SPR | Use | State |
|---|---|---|
| `0x4800` | bit n enables line n (set/clear routine `0x02027104`) | reads `00808000` in the loader on the camera (`logs/lcdprobe-*.json`): lines 15 and 23 |
| `0x4804` | bit n = 0 sends line n to vector `0x50`, 1 to `0x80` (routine `0x0202714c`); the stock firmware calls it once, for line 7 (`0x0203d374`) | reads `00000000` on the camera |
| `0x480c` | number of the pending line: bits 0..4 for vector `0x50`, bits 16..20 for `0x80`; above 29 is ignored by the stock code | camera: `0000000f` as found (line 15, USB, pending, in the `0x50` half although its `0x4804` bit is 0), `00000000` with every line masked |

- The table for `0x50` (`0x0206a17c`) has a handler for every line in use; the one for `0x80` (`0x0206a104`) lacks 16, 23 and 27.
- Lines: 0..3 timers, 14 capture, 15 USB, 22 JPEG decoder, 23 rotation engine. 16 (registers around `0xb840`) and 27 (around
  `0xd014`) are not identified; no call that enables 27 was seen.
- The BootROM uses line 15 (another USB set-up: line 29) and enables only bit 1 of `0x18` (vector `0x50`), without writing `0x4804`: consistent with the
  above. The first notes and the emulator had the meaning of `0x4804` the wrong way round.

## First run of irqtests on the camera (2026-12-23, 14:35)

`c-programs/irqtests/` build `22c61f3831ae71b7`, `logs/irqtests-20261223-*.log` (not in Git). It gave the register values above (I1, first half of I2), then: timer 3
with its `0x4804` bit set and only bit 1 of `0x18` on, three times: no interrupt. The same with bits 1 and 2 on: the camera stopped, and
restarted by itself into the stock firmware. Explanation: the interrupt was taken through vector `0x80` of the BootROM, because bit 14 of `0x18` was clear, so our vectors were not used.
The emulator with these rules gives the same log, line for line, and setting the base and bit 14 as the stock bootstrap does cured it.

## Second run (2026-12-23, 14:40): what an interrupt does

Build `3256718aeaff9cfa`, 24 interrupts from timers 2 and 3, all 16 runs came back intact:

- **Entry** clears only the enable bit of its own vector (bit 1 for `0x50`, bit 2 for `0x80`). The handler finds the program's registers, r1 included, and
  nothing is written to the stack. The return address is exact: no instruction skipped or repeated.
- **`l.rfe`** gives back the enable bit, the compare flag and the carry, whatever the handler left in them.
- **Registers**: after `0x50` the hardware gives back none. After `0x80` it gives back r2 to r13 and the odd ones from r15 on (r29 was not
  tested), but not r1 nor the even ones from r14 on. Those are the registers a C function saves itself, which is why the stock stub can call C after saving
  only r9 and the two SPRs.
- **Priority**: with both due, `0x80` goes first, whichever line has the lower number; within a vector the lower line (2 before 3).
- **Nesting**: `0x80` interrupts a handler of `0x50` without being asked; `0x50` does not interrupt one of `0x80`. Setting the enable bit again inside a
  handler does not let the same vector in: the second line waits for `l.rfe`.
- **`0x480c`** also shows what is being served: bit 24 in a handler of `0x50`, bit 25 in one of `0x80`, bits 25 and 26 in one of `0x80` that interrupted `0x50`.
  Read `00000000` with nothing pending and none served, so line 0 cannot be told from none by the number alone.

## Third run (2026-12-23, 14:50): latency, and the registers that might have frozen the camera

Build `c4ea22597c035475`, `logs/irqtests-20261223-145007.log` and `logs/irqtests-i6-*.log` (not in Git). It repeated the results above.

**I8, delay from timer 3's expiry to the first instructions of the handler at `0x50`** (timer 3's own count, steps of 56 ns, 144 MHz, 2000 interrupts a
second for 2 s each; the time to save registers comes on top):

| Meanwhile | Least | Mean | Most |
|---|---|---|---|
| idle loop | 0.06 us | 0.06 us | 0.56 us |
| USB, keys, log served | 0.28 us | 0.33 us | 0.83 us |
| the same, and full-screen DMA without a pause (165 frames in 2 s) | 0.28 us | 0.44 us | 5.06 us |

With the screen running 96 % came within 0.9 us. No interrupt was lost in the two loaded runs (4000 of about 4000). The SDK itself never masks interrupts for long; an
application that does adds that time. Not measured: with the camera's capture DMA, sound or the card running, or through `0x80`.

**I6 and the rest of I2**, read over USB through the running image (`Space.SPR` reads of `apxtool`), in three passes and two orders. None froze the camera:

| SPR | Value | |
|---|---|---|
| `0x0000`, `0x0001`, `0x0002` | `65803200`, all three | version, units present and CPU configuration in the manual; the same value three times, so not to be decoded as such |
| `0x0005`, `0x0006` | 0 | cache configuration in the manual |
| `0x0011` | 0 | the manual's status register; here it is `0x18` |
| `0x0400`..`0x043f` | 0 | register sets 0 and 1 in the manual. r1 cannot be 0, so the registers are **not** reachable there: an RTOS must save them with ordinary code |

The first request for `0x0001` timed out on the USB side; the image went on running and the read worked in both later passes. Unexplained.

The emulator now gives, for the same program (mean, most): 0.06 and 0.61 us idle, 0.39 and 0.67 us with USB and keys, 0.44 and 5.06 us with the screen.

## Read from the loader (test I3, 2026-12-23)

On the camera, loader entered with `0xDA` from the running stock firmware, read-only memory reads (`Cam.read_all`):

- SRAM `0x000..0x3ff` is byte-identical to the stock flash at `0x200..0x5ff`: the **stock firmware's** vectors and stubs, still there while the
  loader runs (`0x50` jumps to `0x1cc`, which calls `0x02027010`; `0x80` to `0x2a4`, which calls `0x02026f30`; `0x00` and `0x10` to `0x304`; the
  others to stubs that pass their own number to `0x1c2c`). The first 256 bytes read the same in two sessions.
- So this does not show the vectors the BootROM uses. The loader did not put a table of its own there; where its vectors are, or whether it
  polls, is still unknown.
- BootROM `0x100000..0x1003ff` reads as zeros through the loader too, so the zeros of the published image are not a dumping error.

## Who saves the registers

- Vector `0x50`: the stub (flash `0x3cc`; the BootROM's own at `0x4878` is alike) saves r2..r9, r11..r13, the odd registers r15..r31, and SPRs `0x20` and
  `0x40`.
- Vector `0x80`: the stub (flash `0x4a4`) saves only r9 and the two SPRs, then calls C code that overwrites r3 and others: the hardware keeps those (above).
  An own handler at `0x80` must save r1, r14, r16 and the other even registers up to r30 if it changes them; C code does.

## Also noted

- **144 MHz is the stock clock**, not an overclock: the flash bootstrap writes `885c=112a8800`, `8858=1123` (flash `0x15f4..0x1618`), or
  `885c=04650000`, `8858=1163` in its other branch, which looks like the same speed from another reference (inferred from the PLL2 pair
  scaling alike). `96 MHz` is what the BootROM's USB loader leaves. Printer strobes are counted in CPU loops: run that code at 144 MHz only.
- The first 1 KiB of the BootROM image reads as zeros; the reset code and the ROM's vectors should be there, so they are probably hidden (it reads as zeros on this camera too, see I3 above).

## No unknown instruction in the stock firmware (2026-12-23)

Static: following jumps from the entry point and from every function that begins by pushing registers reaches 105,909 instructions of the application
(`re/stock-211646.dis`). The assembler knows all of them, and they are ordinary integer instructions: no custom opcode, no multiply-accumulate, no `l.ff1`, `l.cmov`,
rotate or sign extension instruction. So nothing there hints at additions by the vendor. The BootROM was not searched this way.
