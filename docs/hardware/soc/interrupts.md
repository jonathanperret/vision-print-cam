# Interrupts

32 interrupt lines (IRQs), each sent to one of two vectors. Measured on the camera (**M**) unless marked. Every peripheral can also be polled: none needs its interrupt.

## Registers

| Register | Meaning |
|---|---|
| `CPU_SR` (`0x0018`) bits 1, 2 | let vector `0x50`, `0x80` in |
| `CPU_SR` bit 14, `CPU_VBASE` (`0x0050`) | vectors at the base in `CPU_VBASE` instead of the BootROM's |
| `PIC_IE` (`0x4800`) | bit n: line n on |
| `PIC_VEC` (`0x4804`) | bit n: 0 line n goes to vector `0x50`, 1 to `0x80` |
| `PIC_PND` (`0x480c`) | 4:0 the line pending for vector `0x50`, 20:16 for `0x80`; 24 a handler of `0x50` runs, 25 one of `0x80`, 26 one of `0x80` that interrupted `0x50` |
| `PIC_14` (`0x4814`) | unknown; bit 1 is the only one seen written, set once at start-up (F) |

`PIC_PND` (`0x480c`) reads 0 with nothing pending, and also for line 0: look at the timer's own status to tell. A line stays pending until its peripheral is acknowledged; there is nothing to acknowledge in the controller.

## Lines

| Line | Peripheral | How the peripheral is acknowledged | Known |
|---|---|---|---|
| 0–3 | timers 0–3 | `TMR0_STA` (`0x98a8`) + 4 n, bit 5 | M (2, 3), F |
| 4 | screen controller | `LCD_PND` (`0xa804`) bits 8–12 | F |
| 5 | PMIC: a second has passed, alarm | `PMIC_CPND` (`0x88e4`) | F |
| 6 | loudspeaker | `SPK_CMD` (`0x914c`) | F |
| 7 | pins | `PINT_PND` (`0x83cc`) | F |
| 8 | UART | `UART0_STA` (`0x908c`) | F |
| 14 | sensor input (camera interface) | `DVP_PND` (`0xb00c`) | F |
| 15 | USB | reading the MUSB's flags | M |
| 16 | second JPEG peripheral | `JPEG1_FLG_CLR` (`0xb8b0`) | F |
| 18 | microphone | `MIC_STA` (`0x9114`) | F |
| 21 | compositor (display layers) | `COMP_STA` (`0xc80c`) | F |
| 22 | JPEG peripheral | `JPEG0_FLG_CLR` (`0xc0b0`) | F |
| 23 | rotation engine | `ROT_PND` (`0x89a8`) | F |
| 26 | parallel output | `PAR_PND` (`0x9030`) | F |
| 27 | the run-length encoder at `0xd000` | `RLE_PND` (`0xd014`) | F |
| 29 | second USB controller; the BootROM's handler is at `0x105c68` |  | F |
| 12 | not known; found pending all the time, whatever the ADC does, its clock gate closed included (M) |  | ? |
| 9–11, 13, 17, 19, 20, 24, 25, 28, 30, 31 |  |  | ? |

Any line can go to either vector. The BootROM uses vector `0x50` only.

## What happens

**Entry.** The CPU finishes the instruction, clears the enable bit of the vector taken (bit 1 or 2 of `CPU_SR` (`0x0018`)), puts the address of the next instruction in `CPU_EPC` (`0x0040`) and goes to the vector. Nothing is written to
the stack; r1 is the program's.

**Return.** `l.rfe` goes to `CPU_EPC` (`0x0040`) and gives back the enable bit, the compare flag and the carry, whatever the handler left in them.

**Registers.** The two vectors differ:

| Vector | The hardware gives back at `l.rfe` | The handler must save |
|---|---|---|
| `0x50` | none | every register it changes |
| `0x80` | r2–r13 and the odd ones from r15 on (r29 was not tested) | r1 and the even ones from r14 on: those a C function saves by itself |

A handler that calls compiled code must also save r9, and registers `CPU_20` (`0x0020`) and `CPU_EPC` (`0x0040`) if another interrupt may come in meanwhile; the BootROM's own handler saves both (F).

**Priority.** With both due, `0x80` goes first whatever the lines' numbers. In one vector the lower line goes first.

**Nesting.** `0x80` interrupts a handler of `0x50` without being asked. `0x50` never interrupts one of `0x80`. Setting the enable bit again inside a handler does **not** let the same vector in: the next one waits for `l.rfe`.

**Delay**, from a timer's end to the first instruction at vector `0x50`: 0.06 us in an idle loop, 0.33 us (0.83 at most) with USB and keys served, 0.44 us (5.06 at most) with the screen's DMA running. With the sensor, sound or the card
running, or through `0x80`: not measured.

## Taking an interrupt, step by step

1. Write the handler's stub at base + `0x50`: 16 bytes, so four instructions, usually a jump. The on-chip RAM at 0 is the usual place (base 0, the stub at address `0x50`); keep what was there and put it back at the end. **Only base 0 was seen on a camera** (M, and F: the cameras as sold write 0): that another base moves the vectors is what the register is for (I), [not tried](../open-questions.md#cpu-memory-start).
2. Make the CPU see the new code ([cpu.md](cpu.md#caches)).
3. **Write the base to register `CPU_VBASE` (`0x0050`)**, 0 included: what it holds at a program's start is not known. Then set bit 14 of `CPU_SR` (`0x0018`). **Without bit 14 the first interrupt goes to the BootROM and the camera stops** (seen).
4. Clear bit n of `PIC_VEC` (`0x4804`); acknowledge the peripheral; set bit n of `PIC_IE` (`0x4800`); set bit 1 of `CPU_SR`.

In the handler: save, read `PIC_PND` (`0x480c`), serve the peripheral, acknowledge the interrupt in it, restore, `l.rfe`.

**A handler of vector `0x50` saves every register it changes, and puts each back before `l.rfe`**: the hardware saves none, and the interrupt comes between any two instructions of the program. That includes the scratch
registers of the handler itself and of every routine it calls, r9 if it calls one with `l.jal`, and the registers used to hold a register's number or a mask. A program that reads a register, changes the value and
writes it back has the value in a CPU register in between: a handler that uses that same register for its own work makes the program write the handler's value. The compare flag and the carry need no saving
(`l.rfe` gives them back). The stack is the usual place: r1 is the program's at entry, so lower it, store, and raise it again at the end.

Before giving the CPU to another program (the loader included): clear bits 1, 2 and 14 of `CPU_SR` (`0x0018`).

## Example

Line 1, timer 1, on vector `0x50`, with a handler that counts in a word of memory. It takes as given [the start-up of the examples](programs.md#the-start-up-of-the-examples): r0 = 0, a stack, its macros, and timer 1 running ([the example of timers.md](timers.md#example-a-regular-interrupt)).

```
    .equ    TICKS, 0x02200000       # a word of the program's; not among its code, which the instruction cache holds
    la      r3, handler             # 1: the stub at on-chip 0x50 is one instruction, "l.j handler":
    l.addi  r3, r3, -0x50           #    its word is the distance in instructions (l.j is opcode 0)
    l.srli  r3, r3, 2
    l.sw    0x50(r0), r3            # 2: nothing to do, on-chip RAM is not cached
    wr      CPU_VBASE, 0            # 3: the base, then bit 14
    setb    CPU_SR, CPU_SR_VBEN
    wr      PIC_IE, 0               #    lines that a program before left on: off
    clrb    PIC_VEC, PIC_VEC_TMR1   # 4: line 1 to vector 0x50
    wr      TMR1_STA, TMR1_STA_ACK  #    acknowledge the peripheral
    setb    PIC_IE, PIC_IE_TMR1     #    line 1 on
    setb    CPU_SR, CPU_SR_IE50     #    vector 0x50 let in
    l.j     program                 # the program goes on; the handler comes in between its instructions

handler:
    l.addi  r1, r1, -8              # vector 0x50: save every register the handler changes
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.mfspr r3, r0, PIC_PND         # bits 4:0: the line. With several lines on, decide by it
    l.addi  r3, r0, 0x20            # acknowledge in the peripheral: timer 1's status, bit 5
    l.mtspr r0, r3, TMR1_STA
    li      r4, TICKS               # the work
    l.lwz   r3, 0(r4)
    l.addi  r3, r3, 1
    l.sw    0(r4), r3
    l.lwz   r3, 0(r1)               # restore
    l.lwz   r4, 4(r1)
    l.addi  r1, r1, 8
    l.rfe

program:                            # the program's loop. Feed the watchdog on every pass: feeding only while waiting
    wr      WDT_CON, WDT_CON_FEED | 5 # for the next tick starves it once the work of a pass takes longer than a tick
#   the work of one pass goes here
    l.j     program
```

Run in an emulator of this camera, with a loop of its own as the work: with the timer at 1000 a
second, the word had grown by 1000 after 1.000 s, and the registers of the program between were
kept. As written, it ran on past 5 s with the watchdog on.
**Run on the camera**, with the same loop: 1000 interrupts in the second, the registers kept.
The stub's place, on-chip `0x50`, is not given back here:
a program that returns to whoever started it keeps the word that was there and puts it back.

## Traps

- **The printer**: no interrupt while its head is on; it would lengthen a pulse ([../camera/printer.md](../camera/printer.md)).
- A program started after another one finds lines on: it must clear `PIC_IE` (`0x4800`) before it sets the enable bits.

**Sources.** [Measurements and logs](../../../re/interrupts.md).
