# The screen: power on, reset and set up the panel, draw four grey bars as an NV21
# picture in RAM, send it with the compositor (display.md, "Sending a frame"),
# then turn the backlight on. Landscape 320 x 240, command 36 = a0 (screen.md).
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .include "pm.inc"
    .include "panel.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    RAM_START                         # the picture lives in the RAM chip
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop

    # the picture: NV21, 320 x 240, 320 bytes a line
    # luma at 0x02100000, chroma (V,U pairs) at 0x02112c00 (120 lines of 320 bytes)
    l.movhi r10, 0x0210               # luma
    l.movhi r11, 0x0211               # chroma = luma + 0x12c00
    l.ori   r11, r11, 0x2c00
    l.ori   r12, r0, 0                # row
1:  l.ori   r13, r0, 0                # x
2:  l.sfltui r13, 80                  # bar: x < 80 -> 0x20, < 160 -> 0x70, < 240 -> 0xb0, else 0xf0
    l.bnf   3f
    l.nop
    l.ori   r14, r0, 0x20
    l.j     7f
    l.nop
3:  l.sfltui r13, 160
    l.bnf   4f
    l.nop
    l.ori   r14, r0, 0x70
    l.j     7f
    l.nop
4:  l.sfltui r13, 240
    l.bnf   5f
    l.nop
    l.ori   r14, r0, 0xb0
    l.j     7f
    l.nop
5:  l.ori   r14, r0, 0xf0
7:  l.add   r15, r10, r13
    l.sb    0(r15), r14               # luma of this pixel
    l.addi  r13, r13, 1
    l.sfltui r13, 320
    l.bf    2b
    l.nop
    l.addi  r10, r10, 320             # next line
    l.addi  r12, r12, 1
    l.sfltui r12, 240
    l.bf    1b
    l.nop
    # chroma: neutral (0x80) everywhere
    l.movhi r14, 0x8080
    l.ori   r14, r14, 0x8080
    l.or    r15, r11, r0
    l.movhi r17, 0x0000
    l.ori   r17, r17, 0x9600
    l.add   r16, r11, r17             # end of the chroma plane
6:  l.sw    0(r15), r14
    l.addi  r15, r15, 4
    l.sfltu r15, r16
    l.bf    6b
    l.nop

    # the power chip: supplies and bus (power.md, "Turning on")
    l.jal   pm_on
    l.nop
    # the panel: reset, then set-up (screen.md, display.md)
    l.jal   panel_reset
    l.nop
    l.jal   panel_init
    l.nop
    l.jal   panel_init_commands
    l.nop
    # the panel's window for 320 x 240, and the pixels to come: 2a, 2b, then 2c
    l.ori   r3, r0, 0x2a              # columns 0..319
    l.jal   panel_cmd
    l.nop
    l.ori   r3, r0, 0x00
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x00
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x01
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x3f
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x2b              # lines 0..239
    l.jal   panel_cmd
    l.nop
    l.ori   r3, r0, 0x00
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x00
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x00
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0xef
    l.jal   panel_data
    l.nop
    l.ori   r3, r0, 0x2c              # write memory; then PE2 high (data)
    l.jal   panel_cmd
    l.nop
    SETBITS 0x8010, 0x4

    # the frame (display.md, "Sending a frame", steps 3 to 9); caches are off here
    SETSPR  0xa800, 0                 # step 3
    SETSPR  0xc800, 0
    SETSPR  0xa804, 0x00809f00
    SETSPR  0xc80c, 0
    SETSPR  0xc810, 0x00ef013f        # step 4: (h-1) << 16 | (w-1), twice
    SETSPR  0xc820, 0x00ef013f
    SETSPR  0xc828, 0x02100000        #   planes
    SETSPR  0xc830, 0x02112c00
    SETSPR  0xc82c, 0x50              #   line lengths / 4
    SETSPR  0xc834, 0x50
    SETSPR  0xc920, 0x10000           # step 5: scaler, 1 to 1
    SETSPR  0xc924, 0x10000
    SETSPR  0xc928, 0x00ef013f
    SETSPR  0xc92c, 0x00ef013f
    SETSPR  0xc818, 0x00052081        # step 6: order 0, scaler, RGB565, colour adjust
    SETSPR  0xa840, 320               # step 7: the screen's size and count
    SETSPR  0xa844, 240
    SETSPR  0xa848, 319
    SETSPR  0xa84c, 239
    SETSPR  0xa854, 0x000257ff        # 2 w h - 1
    SETSPR  0xa85c, 0x02100008
    SETSPR  0xa868, 0
    SETSPR  0xa86c, 0
    SETSPR  0xa800, 0x11              # step 8: it goes
    SETSPR  0xc800, 3
    SETSPR  0xa800, 0x13
    # step 9: done when bit 31 and bit 3 of 0xa804, and bit 0 of 0xc80c
8:  l.mfspr r3, r0, 0xa804
    l.movhi r4, 0x8000
    l.ori   r4, r4, 0x8
    l.and   r3, r3, r4
    l.sfeq  r3, r4                    # both bits 31 and 3 set
    l.bf    9f
    l.nop
    l.j     8b
    l.nop
9:  l.mfspr r3, r0, 0xc80c
    l.andi  r3, r3, 1
    l.sfeqi r3, 0
    l.bf    8b
    l.nop
    SETSPR  0xc800, 0
    SETSPR  0xc80c, 0
    SETSPR  0xa804, 0x00800800
    # the picture is in the panel now; the backlight last (screen.md, "Set-up" step 3)
    l.jal   pm_backlight_on
    l.nop
    l.movhi r7, hi(msg_2)
    l.ori   r7, r7, lo(msg_2)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_1: .asciz "screen: picture drawn, sending\n"
msg_2: .asciz "screen: frame sent, backlight on\n"
    .balign 4
# the panel's commands (screen.md, "Commands used" and "Set-up"); records of
# [count, command, data...]; 36 = a0 for landscape 320 x 240
panel_table:
    .byte 3, 0xfd, 0x06, 0x08
    .byte 3, 0x61, 0x07, 0x04
    .byte 4, 0x62, 0x00, 0x04, 0x40
    .byte 4, 0x65, 0x08, 0x10, 0x21
    .byte 4, 0x66, 0x08, 0x10, 0x21
    .byte 3, 0x67, 0x21, 0x40
    .byte 5, 0x68, 0x9f, 0x30, 0x2a, 0x21
    .byte 4, 0xb1, 0x0f, 0x02, 0x04
    .byte 2, 0xb4, 0x01
    .byte 5, 0xb5, 0x02, 0x02, 0x0a, 0x14
    .byte 6, 0xb6, 0x44, 0x00, 0x9f, 0x00, 0x02
    .byte 3, 0xe6, 0x00, 0xff
    .byte 7, 0xe7, 0x01, 0x04, 0x03, 0x03, 0x00, 0x12
    .byte 4, 0xe8, 0x00, 0x50, 0x00
    .byte 2, 0xec, 0x52
    .byte 2, 0xdf, 0x11
    .byte 9, 0xe0, 0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16
    .byte 9, 0xe3, 0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05
    .byte 3, 0xe1, 0x2f, 0x76
    .byte 3, 0xe4, 0x75, 0x2f
    .byte 7, 0xe2, 0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f
    .byte 7, 0xe5, 0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26
    .byte 3, 0xf6, 0x01, 0x30
    .byte 4, 0xf1, 0x01, 0x01, 0x02
    .byte 3, 0xfd, 0xfa, 0xfc
    .byte 2, 0x3a, 0x55
    .byte 2, 0x35, 0x00
    .byte 2, 0x36, 0xa0
    .byte 0
