# Timers polled, no interrupts: timers.md "A regular interrupt, or a stop watch". Also a closed gate.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    rd      r4, 0x8840
    li      r3, s0
    l.jal   show
    bic     0x8840, 0x3800
    wr      0x9830, 0x0009          # count CPU cycles
    wr      0x9838, 0xffff
    wr      0x9834, 0
    l.addi  r3, r0, 1000
1:  l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    1b
    rd      r4, 0x9834
    li      r3, s1
    l.jal   show
    wr      0x9810, 0x3809          # timer 1, /128, period 100 Hz: poll the status
    wr      0x9818, 144000000 / 100 / 128 - 1
    wr      0x9814, 0
    wr      0x98ac, 0x20
    l.addi  r3, r0, 50
    l.jal   delay_ms
    rd      r4, 0x9814
    li      r3, s2
    l.jal   show
    bis     0x8840, 0x2000          # close timer 3's gate again (deliberate)
    rd      r2, 0x9834
    l.addi  r3, r0, 1
    l.jal   delay_ms
    rd      r4, 0x9834
    l.sub   r4, r4, r2
    li      r3, s3
    l.jal   show
2:  l.j     2b
    str     s0, "8840 as found "
    str     s1, "timer3 cycles for 1000 turns (expect about 6000) "
    str     s2, "timer1 count after 50 ms (expect about 5600 of 11250) "
    str     s3, "timer3 moved with its gate closed "
