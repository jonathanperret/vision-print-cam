# Timers and interrupts: interrupts.md "Taking an interrupt", timers.md.
    .include "macros.inc"
    .section .text
    .global _start
    .equ SAVE3, 0x100
    .equ SAVE4, 0x104
    .equ SAVE5, 0x108
    .equ N1,    0x110           # timer 1 interrupts (vector 0x50)
    .equ N2,    0x114           # timer 2 interrupts (vector 0x80)
    .equ PEND,  0x118           # last 0x480c seen by each
    .equ PEND2, 0x11c
    .equ SAVE24, 0x120
    .equ SAVE25, 0x124
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    wr      0x4800, 0           # interrupts.md "Traps": lines left on by others
    l.sw    N1(r0), r0
    l.sw    N2(r0), r0
    # stubs: 4 instructions each at 0x50 and 0x80 (vector base 0)
    li      r3, stub50
    l.addi  r4, r0, 0x50
    l.jal   copy16
    li      r3, stub80
    l.addi  r4, r0, 0x80
    l.jal   copy16
    l.ori   r3, r0, 0x2000      # cpu.md: empty the instruction cache after writing code
    l.mfspr r4, r3, 0
    l.andi  r5, r4, 0xfffe
    l.mtspr r3, r5, 0
    l.mtspr r0, r0, 0x2008
    l.mtspr r3, r4, 0
    wr      0x0050, 0
    bis     0x0018, 1 << 14
    bic     0x8840, 0x1800      # gates of timers 1 and 2
    # timer 1: 100 per second (timers.md "A regular interrupt")
    wr      0x9810, 0x3809
    wr      0x9818, 144000000 / 100 / 128 - 1
    wr      0x9814, 0
    # timer 2: 50 per second, on vector 0x80
    wr      0x9820, 0x3809
    wr      0x9828, 144000000 / 50 / 128 - 1
    wr      0x9824, 0
    bic     0x4804, 1 << 1
    bis     0x4804, 1 << 2
    wr      0x98ac, 0x20
    wr      0x98b0, 0x20
    bis     0x4800, (1 << 1) | (1 << 2)
    # flag must survive the handler
    bis     0x0018, 0x6
    l.addi  r3, r0, 1000
    l.jal   delay_ms
    bic     0x0018, 0x6
    print   m1
    l.lwz   r4, N1(r0)
    li      r3, s1
    l.jal   show
    l.lwz   r4, N2(r0)
    li      r3, s2
    l.jal   show
    l.lwz   r4, PEND(r0)
    li      r3, s3
    l.jal   show
    l.lwz   r4, PEND2(r0)
    li      r3, s4
    l.jal   show
    # flags and registers kept across interrupts?
    bis     0x0018, 0x6
    l.addi  r10, r0, 0
    l.addi  r12, r0, 0
    li      r2, 3000000
1:  l.sfeq  r10, r10            # set flag, then look at it a few instructions later
    l.nop
    l.nop
    l.bf    2f
    l.addi  r12, r12, 1         # wrong: flag lost
2:  l.addi  r10, r10, 1
    l.sfltu r10, r2
    l.bf    1b
    bic     0x0018, 0x6
    li      r3, s5
    l.ori   r4, r12, 0
    l.jal   show
    # stopping: clear bits 0 and 3
    wr      0x9810, 0
    wr      0x9820, 0
    # cycle counter: timer 3, control 9, period ffff
    bic     0x8840, 0x2000
    wr      0x9830, 0x0009
    wr      0x9838, 0xffff
    wr      0x9834, 0
    rd      r2, 0x9834
    l.addi  r3, r0, 1000
3:  l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    3b
    rd      r4, 0x9834
    l.sub   r4, r4, r2
    li      r3, s6
    l.jal   show
    # free counter
    wr      0x9904, 0xffffffff
    wr      0x9900, 0x42
    l.addi  r3, r0, 100
    l.jal   delay_ms
    wr      0x9900, 0x40
    rd      r4, 0x9908
    li      r3, s7
    l.jal   show
    print   m2
4:  l.j     4b

copy16:                          # 4 words from r3 to r4
    .irp o, 0, 4, 8, 12
    l.lwz   r5, \o(r3)
    l.sw    \o(r4), r5
    .endr
    ret

    .balign 4
stub50:
    l.sw    SAVE3(r0), r3
    l.movhi r3, hi(handler50)
    l.ori   r3, r3, lo(handler50)
    l.jr    r3
stub80:
    l.sw    SAVE24(r0), r24
    l.movhi r24, hi(handler80)
    l.ori   r24, r24, lo(handler80)
    l.jr    r24

handler50:                       # vector 0x50: the hardware gives nothing back
    l.sw    SAVE4(r0), r4
    l.sw    SAVE5(r0), r5
    rd      r4, 0x480c
    l.sw    PEND(r0), r4
    rd      r4, 0x98ac
    l.ori   r4, r4, 0x20
    wrr     r4, 0x98ac
    l.lwz   r4, N1(r0)
    l.addi  r4, r4, 1
    l.sfeqi r4, 0               # spoil the flag on purpose
    l.sw    N1(r0), r4
    l.lwz   r4, SAVE4(r0)
    l.lwz   r5, SAVE5(r0)
    l.lwz   r3, SAVE3(r0)
    l.rfe

handler80:                       # vector 0x80: r2-r13 and odd ones are kept by the hardware
    l.sw    SAVE25(r0), r26
    rd      r25, 0x480c
    l.sw    PEND2(r0), r25
    wr      0x98b0, 0x20
    l.lwz   r25, N2(r0)
    l.addi  r25, r25, 1
    l.sw    N2(r0), r25
    l.lwz   r26, SAVE25(r0)
    l.lwz   r24, SAVE24(r0)
    l.rfe

    str     m1, "after 1 s with timer 1 at 100/s and timer 2 at 50/s:\n"
    str     s1, "vector 0x50 count "
    str     s2, "vector 0x80 count "
    str     s3, "480c seen at 0x50 "
    str     s4, "480c seen at 0x80 "
    str     s5, "flag lost times "
    str     s6, "cycles for 1000 turns "
    str     s7, "free counter in 100 ms "
    str     m2, "irq: done\n"
