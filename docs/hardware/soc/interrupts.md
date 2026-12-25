# Interrupts

32 lines, each sent to one of two vectors. Measured on the camera on 2026-12-23 (**M**) unless marked; source and logs: [re/interrupts.md](../../../re/interrupts.md). Our programs' drivers are polled, but for one interrupt since 2026-12-26: timer 2 starts a picture at the right
moment of the panel's refresh ([lcd.rs](../../../rust-sdk/jt5295/src/lcd.rs), `starter`; ran on the camera). The stock firmware does.

## Registers

| Register | Meaning |
|---|---|
| `0x0018` bits 1, 2 | let vector `0x50`, `0x80` in |
| `0x0018` bit 14, `0x0050` | vectors at the base in `0x0050` instead of the BootROM's |
| `0x4800` | bit n: line n on |
| `0x4804` | bit n: 0 line n goes to vector `0x50`, 1 to `0x80` |
| `0x480c` | 4:0 the line pending for vector `0x50`, 20:16 for `0x80`; 24 a handler of `0x50` runs, 25 one of `0x80`, 26 one of `0x80` that interrupted `0x50` |
| `0x4814` | bit 1 set by the stock set-up; unknown |

`0x480c` reads 0 with nothing pending, and also for line 0: look at the timer's own status to tell. A line stays pending until its block is acknowledged; there is nothing to acknowledge in the controller.

## Lines

The stock firmware's tables of handlers are at `0x0206a17c` (vector `0x50`) and `0x0206a104` (vector `0x80`), F.

| Line | Block | Stock handler | How the block is acknowledged | Known |
|---|---|---|---|---|
| 0–3 | timers 0–3 | `0x02028f4c`, `f90`, `fd4`, `0x02029018` | `0x98a8` + 4 n, bit 5 | M (2, 3), F |
| 4 | screen controller | `0x020307d8` | `0xa804` bits 8–12 | F |
| 5 | power chip: a second has passed, alarm | `0x0202aa48` | `0x88e4` | F |
| 6 | loudspeaker | `0x0202baf0` | `0x914c` | F |
| 7 | pins | `0x02028a04` | `0x83cc` | F |
| 8 | UART | `0x02028da8` | `0x908c` | F |
| 14 | sensor input | `0x0202efa8` | `0xb00c` | F |
| 15 | USB | | reading the MUSB's flags | M |
| 16 | second JPEG block | `0x02031198` | `0xb8b0` | F |
| 18 | microphone | `0x0202c230` | `0x9114` | F |
| 21 | compositor | `0x0202e2b4` | `0xc80c` | F |
| 22 | JPEG block | `0x02032320` | `0xc0b0` | F |
| 23 | rotation engine | `0x0202dde4` | `0x89a8` | F |
| 26 | parallel output | `0x0202daf0` | `0x9030` | F |
| 27 | the block at `0xd000` | `0x0202e188` | `0xd014` | F |
| 29 | second USB controller (BootROM) | ROM `0x105c68` | | F |
| 12 | not known; pending all the time in our programs, whatever the ADC does, its clock off included (M, 2026-12-25) | no handler | | ? |
| 9–11, 13, 17, 19, 20, 24, 25, 28, 30, 31 | | no handler | | ? |

The stock firmware sends only line 7 to vector `0x80` (`0x0203d374`). The BootROM uses vector `0x50` only.

## What happens

**Entry.** The CPU finishes the instruction, clears the enable bit of the vector taken (bit 1 or 2 of `0x0018`), puts the address of the next instruction in `0x0040` and goes to the vector. Nothing is written to
the stack; r1 is the program's.

**Return.** `l.rfe` goes to `0x0040` and gives back the enable bit, the compare flag and the carry, whatever the handler left in them.

**Registers.** The two vectors differ:

| Vector | The hardware gives back at `l.rfe` | The handler must save |
|---|---|---|
| `0x50` | none | every register it changes |
| `0x80` | r2–r13 and the odd ones from r15 on (r29 was not tested) | r1 and the even ones from r14 on: those a C function saves by itself |

A handler that calls C code must also save r9 and registers `0x0020` and `0x0040`, as the stock stubs do (F).

**Priority.** With both due, `0x80` goes first whatever the lines' numbers. In one vector the lower line goes first.

**Nesting.** `0x80` interrupts a handler of `0x50` without being asked. `0x50` never interrupts one of `0x80`. Setting the enable bit again inside a handler does **not** let the same vector in: the next one waits for `l.rfe`.

**Delay**, from a timer's end to the first instruction at vector `0x50`: 0.06 us in an idle loop, 0.33 us (0.83 at most) with USB and keys served, 0.44 us (5.06 at most) with the screen's DMA running. With the sensor, sound or the card
running, or through `0x80`: not measured.

## Taking an interrupt, step by step

1. Write the handler's stub at base + `0x50`: 16 bytes, so four instructions, usually a jump. The on-chip RAM at 0 is the usual place; keep what was there and put it back at the end.
2. Make the CPU see the new code ([cpu.md](cpu.md#caches)).
3. Write the base to `0x0050`, set bit 14 of `0x0018`. **Without bit 14 the first interrupt goes to the BootROM and the camera stops** (seen).
4. Clear bit n of `0x4804`; acknowledge the block; set bit n of `0x4800`; set bit 1 of `0x0018`.

In the handler: save, read `0x480c`, serve the block, acknowledge it in the block, restore, `l.rfe`.

Before giving the CPU to another program (the loader included): clear bits 1, 2 and 14 of `0x0018` as [end.rs](../../../rust-sdk/jt5295/src/end.rs) does.

## Traps

- **The printer**: no interrupt while its head is on; it would lengthen a pulse ([../camera/printer.md](../camera/printer.md)).
- The stock firmware leaves lines on. A program started after it must clear `0x4800` or never set the enable bits.
- `0x4804` had its meaning written the wrong way round in our first notes; the table above is what was measured.
