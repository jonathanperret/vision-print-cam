# Colour bars and HELLO on the screen. overview.md, cpu.md, ram.md, display.md, screen.md, power.md, gpio.md.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   dcache_on
    print   m1
    l.jal   screen_init
    print   m2
    l.jal   bars
    l.addi  r3, r0, 72
    l.addi  r4, r0, 96
    li      r5, hello
    l.addi  r6, r0, 5
    l.jal   big_text
    li      r3, 0x02100000
    li      r4, 320 * 240 * 3 / 2
    l.jal   dflush
    li      r3, 0x02100000
    li      r4, 0x02112c00
    li      r5, 0x52081
    l.jal   screen_frame
    l.jal   backlight_on
    print   m3
1:  l.j     1b
    str     m1, "screen: set-up\n"
    str     m2, "screen: panel ready\n"
    str     m3, "screen: frame sent, backlight on\n"
    .section .bytes, "a"
hello:
    .byte 0x11,0x11,0x11,0x1f,0x11,0x11,0x11    # H
    .byte 0x1f,0x10,0x10,0x1e,0x10,0x10,0x1f    # E
    .byte 0x10,0x10,0x10,0x10,0x10,0x10,0x1f    # L
    .byte 0x10,0x10,0x10,0x10,0x10,0x10,0x1f    # L
    .byte 0x0e,0x11,0x11,0x11,0x11,0x11,0x0e    # O
