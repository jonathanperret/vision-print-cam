# Hello on the UART. overview.md, programs.md, clocks-power.md, uart.md.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144            # the UART divider counts from 144 MHz
    l.jal   uart_init
    print   msg
    li      r3, label
    li      r4, 0x12345678
    l.jal   show
1:  l.j     1b
    str     msg, "hello world from the reference\n"
    str     label, "word "
