# Overlay, order 3, the "landscape picture in the panel's order" recipe, tearing line:
# display.md "Overlays", "The order", "A landscape picture in the panel's order", "Tearing".
    .include "macros.inc"
    .section .text
    .global _start
    .equ YA, 0x02100000
    .equ CA, 0x02112c00
    .equ OVL, 0x02130000
    .equ BY, 0x02140000          # 448-byte pitch buffer (multiple of 64)
    .equ BC, 0x02170000
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   dcache_on
    l.jal   screen_init
    l.jal   bars
    li      r3, YA
    li      r4, 115200
    l.jal   dflush
    # overlay 0: 64 x 32 of colour 1 (top half) and 2 (half opaque)
    li      r10, OVL
    l.addi  r12, r0, 0
1:  l.sfltsi r12, 1024
    l.addi  r13, r0, 1
    l.bf    2f
    l.addi  r13, r0, 2
2:  l.sb    0(r10), r13
    l.addi  r10, r10, 1
    l.addi  r12, r12, 1
    l.sfltsi r12, 2048
    l.bf    1b
    li      r3, OVL
    l.addi  r4, r0, 2048
    l.jal   dflush
    li      r10, 0x50000            # palette of overlay 0
    l.sw    0(r10), r0
    li      r12, 0x001fffff          # 1: white, opacity 31
    l.sw    4(r10), r12
    li      r12, 0x0010f800          # 2: red, opacity 16
    l.sw    8(r10), r12
    wr      0xc83c, (31 << 16) | 63
    wr      0xc840, (100 << 16) | 128
    wr      0xc844, OVL
    wr      0xc848, 2048 - 1
    wr      0xc85c, 0
    li      r3, YA
    li      r4, CA
    li      r5, 0x52083             # picture + overlay 0, order 0
    l.jal   screen_frame
    l.jal   backlight_on
    print   m1
    l.addi  r3, r0, 500
    l.jal   delay_ms
    # order 3: turned by a half; addresses are of the pixel read first (h-1)*pitch + w-1
    li      r3, YA + 239 * 320 + 319
    li      r4, CA + 119 * 320 + 319
    li      r5, 0x52083 | (3 << 8)
    l.jal   screen_frame
    print   m2
    l.addi  r3, r0, 500
    l.jal   delay_ms
    # landscape picture in a 448-pitch buffer, sent in the panel's order (36=00) from the event
    li      r10, BY
    l.addi  r12, r0, 0              # y
4:  l.addi  r13, r0, 0              # x
5:  l.sfltsi r13, 160
    l.addi  r15, r0, 60             # left half dark
    l.bf    6f
    l.addi  r15, r0, 200
6:  l.sfltsi r12, 40                # white stripe on top
    l.bnf   7f
    l.addi  r15, r0, 255
7:  l.sb    0(r10), r15
    l.addi  r10, r10, 1
    l.addi  r13, r13, 1
    l.sfltsi r13, 320
    l.bf    5b
    l.addi  r10, r10, 448 - 320
    l.addi  r12, r12, 1
    l.sfltsi r12, 240
    l.bf    4b
    li      r10, BC
    li      r15, 0x80808080
    l.addi  r12, r0, 448 * 120 / 4
8:  l.sw    0(r10), r15
    l.addi  r10, r10, 4
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    8b
    li      r3, BY
    li      r4, 448 * 240
    l.jal   dflush
    li      r3, BC
    li      r4, 448 * 120
    l.jal   dflush
    l.addi  r3, r0, 0x36
    l.jal   screen_cmd
    l.addi  r3, r0, 0x00
    l.jal   lcd_byte
    l.addi  r3, r0, 0x2a
    l.jal   screen_cmd
    .irp b, 0, 0, 0, 0xef
    l.addi  r3, r0, \b
    l.jal   lcd_byte
    .endr
    l.addi  r3, r0, 0x2b
    l.jal   screen_cmd
    .irp b, 0, 0, 1, 0x3f
    l.addi  r3, r0, \b
    l.jal   lcd_byte
    .endr
    l.addi  r3, r0, 0x2c
    l.jal   screen_cmd
    wr      0xa800, 0
    wr      0xc800, 0
    wr      0xa804, 0x00809f00
    wr      0xc80c, 0
    wr      0xc810, 0x013f00ef
    wr      0xc820, 0x00ef013f
    wr      0xc824, 0
    wr      0xc828, BY + 319
    wr      0xc830, BC + 319
    wr      0xc82c, 448 / 4
    wr      0xc834, 448 / 4
    wr      0xc920, 0x10000
    wr      0xc924, 0x10000
    wr      0xc928, 0x013f00ef
    wr      0xc92c, 0x013f00ef
    wr      0xc818, 0x52481
    wr      0xa840, 240
    wr      0xa844, 320
    wr      0xa848, 239
    wr      0xa84c, 319
    wr      0xa854, 0x257ff
    wr      0xa85c, 0x02100008
    wr      0xa868, 0
    wr      0xa86c, 0
    wr      0xa800, 0x31            # look at the tearing line
    wr      0xc800, 3
    wr      0xa804, 0x00901000
    l.jal   wait_te
    l.jal   ticks
    l.ori   r14, r11, 0
    wr      0xa800, 0x33
9:  rd      r31, 0xa804
    l.andi  r31, r31, 8
    l.sfeqi r31, 0
    l.bf    9b
    l.jal   ticks
    l.sub   r4, r11, r14
    l.andi  r4, r4, 0x3fff
    li      r3, s2
    l.jal   show
    wr      0xc800, 0
    wr      0xc818, 0
    print   done
10: l.j     10b

wait_te:                             # r11 = ticks at bit 4 of a804
    push
    l.jal   ticks
    l.ori   r20, r11, 0
1:  rd      r31, 0xa804
    l.andi  r31, r31, 0x10
    l.sfnei r31, 0
    l.bf    2f
    l.jal   ticks
    l.sub   r31, r11, r20
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 1500
    l.bf    1b
    li      r3, teto
    l.jal   puts
2:  l.jal   ticks
    pop
    ret
    str     m1, "frame with overlay sent\n"
    str     m2, "order 3 sent\n"
    str     teto, "no tearing event\n"
    str     s2, "portrait frame ticks (11.8 ms = 387) "
    str     done, "compo: done\n"
