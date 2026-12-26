# Tearing event intervals: display.md "Tearing, or when to send".
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   screen_init
    wr      0xa800, 0x31
    wr      0xc800, 3
    wr      0xa804, 0x00901000
    l.addi  r12, r0, 6
    l.jal   ticks
    l.ori   r14, r11, 0
1:  rd      r31, 0xa804
    l.andi  r31, r31, 0x10
    l.sfnei r31, 0
    l.bnf   1b
    l.jal   ticks
    l.sub   r4, r11, r14
    l.andi  r4, r4, 0x3fff
    l.ori   r14, r11, 0
    li      r3, s1
    l.jal   show
    wr      0xa804, 0x00901000
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    1b
2:  l.j     2b
    str     s1, "interval "
