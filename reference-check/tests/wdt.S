# Watchdog: clocks-power.md "Watchdog". Feed with 50004 (0.46 s) for 1.5 s, then stop feeding.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    wr      0x880c, 0x50004
    rd      r4, 0x880c
    li      r3, s1
    l.jal   show
    l.addi  r10, r0, 15
1:  l.addi  r3, r0, 100
    l.jal   delay_ms
    wr      0x880c, 0x50004
    l.addi  r10, r10, -1
    l.sfnei r10, 0
    l.bf    1b
    print   m1
    l.addi  r10, r0, 0
2:  l.addi  r3, r0, 50
    l.jal   delay_ms
    l.addi  r10, r10, 50
    li      r3, s2
    l.ori   r4, r10, 0
    l.jal   show
    l.j     2b
    str     s1, "880c reads "
    str     m1, "fed 1.5 s, now not feeding\n"
    str     s2, "ms without feeding "
