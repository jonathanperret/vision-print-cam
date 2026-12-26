# Overlay 0 alone, without the main picture (display.md, "Overlays", "Alone, without
# the main picture"): a 64 x 48 overlay at x = 128, y = 96, palette at 0x50000 (256
# words), data at 0x02104000, 64 bytes a line. Index 0 is clear (palette word 0 has
# opacity 0), 1 red, 2 green, 3 blue. Then the frame sent as display.md "Sending a frame".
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
    RAM_START
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop

    # the palette at 0x50000: 256 words, opacity 31 (byte 2) and white
    l.movhi r10, 0x0005
    l.movhi r11, 0x001f
    l.ori   r11, r11, 0xffff
    l.ori   r12, r0, 256
1:  l.sw    0(r10), r11
    l.addi  r10, r10, 4
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    1b
    l.nop
    l.movhi r10, 0x0005
    l.sw    0(r10), r0                # 0: clear
    l.movhi r11, 0x001f
    l.ori   r11, r11, 0xf800
    l.sw    4(r10), r11               # 1: red, opaque
    l.movhi r11, 0x001f
    l.ori   r11, r11, 0x07e0
    l.sw    8(r10), r11               # 2: green
    l.movhi r11, 0x001f
    l.ori   r11, r11, 0x001f
    l.sw    12(r10), r11              # 3: blue
    # read back palette word 1
    l.lwz   r3, 4(r10)
    l.movhi r4, 0x001f
    l.ori   r4, r4, 0xf800
    l.sfeq  r3, r4
    l.bf    2f
    l.nop
    l.movhi r7, hi(msg_bad)
    l.ori   r7, r7, lo(msg_bad)
    l.jal   uart_puts
    l.nop
    l.jal   uart_hex
    l.nop
    l.j     hang
    l.nop
2:  l.movhi r7, hi(msg_pal)
    l.ori   r7, r7, lo(msg_pal)
    l.jal   uart_puts
    l.nop

    SETBITS 0x1800, 1               # data cache on (cpu.md)
    # the overlay's pixels: 64 x 48 bytes at 0x02104000
    l.movhi r10, 0x0210
    l.ori   r10, r10, 0x4000
    l.ori   r13, r0, 0                # y
7:  l.ori   r14, r0, 0                # x
3:  l.sfeqi r14, 0
    l.bf    4f                        # column 0: index 0 (clear)
    l.nop
    l.sfltui r13, 24
    l.bnf   5f                        # y >= 24: index 3
    l.nop
    l.sfltui r14, 32
    l.bnf   8f
    l.nop
    l.ori   r15, r0, 1                # top left: red
    l.j     6f
    l.nop
8:  l.ori   r15, r0, 2                # top right: green
    l.j     6f
    l.nop
5:  l.ori   r15, r0, 3                # bottom: blue
    l.j     6f
    l.nop
4:  l.ori   r15, r0, 0
6:  l.sb    0(r10), r15
    l.addi  r10, r10, 1
    l.addi  r14, r14, 1
    l.sfltui r14, 64
    l.bf    3b
    l.nop
    l.addi  r13, r13, 1
    l.sfltui r13, 48
    l.bf    7b
    l.nop

    l.j 9f
    l.nop
    # clean both from the data cache (cpu.md: 0x181c count less one, then 0x180c address)
    l.ori   r4, r0, 191               # 3072 bytes = 192 lines
    l.mtspr r0, r4, 0x1800 + 0x1c
    l.movhi r4, 0x0210
    l.ori   r4, r4, 0x4000
    l.mtspr r0, r4, 0x180c
    l.ori   r4, r0, 63                # the palette: 1024 bytes = 64 lines
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0005
    l.mtspr r0, r4, 0x180c

9:
    # the power chip and the panel, as in 04-screen-frame.S
    l.jal   pm_on
    l.nop
    l.jal   panel_reset
    l.nop
    l.jal   panel_init
    l.nop
    l.jal   panel_init_commands
    l.nop
    l.ori   r3, r0, 0x2a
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
    l.ori   r3, r0, 0x2b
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
    l.ori   r3, r0, 0x2c
    l.jal   panel_cmd
    l.nop
    SETBITS 0x8010, 0x4

    # the frame (display.md, "Sending a frame"), main picture off, overlay 0 on
    SETSPR  0xa800, 0                 # step 3
    SETSPR  0xc800, 0
    SETSPR  0xa804, 0x00809f00
    SETSPR  0xc80c, 0
    SETSPR  0xc810, 0x00ef013f        # step 4
    SETSPR  0xc820, 0x00ef013f
    SETSPR  0xc828, 0x02100000        # planes (not read with bit 0 off)
    SETSPR  0xc830, 0x02112c00
    SETSPR  0xc82c, 0x50
    SETSPR  0xc834, 0x50
    SETSPR  0xc920, 0x10000           # step 5
    SETSPR  0xc924, 0x10000
    SETSPR  0xc928, 0x00ef013f
    SETSPR  0xc92c, 0x00ef013f
    # the overlay (display.md, "Overlays"): size, place, address, length less one, options
    SETSPR  0xc83c, 0x002f003f        # (h-1) << 16 | (w-1) = 47, 63
    SETSPR  0xc840, 0x00600080        # y << 16 | x = 96, 128
    SETSPR  0xc844, 0x02104000
    SETSPR  0xc848, 0x00000bff        # 3072 bytes, less one
    SETSPR  0xc85c, 0
    SETSPR  0xc818, 0x00052082        # step 6: bit 0 (main picture) off, bit 1 overlay 0 on
    SETSPR  0xa840, 320               # step 7
    SETSPR  0xa844, 240
    SETSPR  0xa848, 319
    SETSPR  0xa84c, 239
    SETSPR  0xa854, 0x000257ff
    SETSPR  0xa85c, 0x02100008
    SETSPR  0xa868, 0
    SETSPR  0xa86c, 0
    SETSPR  0xa800, 0x11              # step 8
    SETSPR  0xc800, 3
    SETSPR  0xa800, 0x13
    # step 9, with a limit of about 2 s so that a stall shows
    l.movhi r20, 0x0010
8:  l.mfspr r3, r0, 0xa804
    l.movhi r4, 0x8000
    l.ori   r4, r4, 0x8
    l.and   r3, r3, r4
    l.sfeq  r3, r4
    l.bf    9f
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    8b
    l.nop
    l.movhi r7, hi(msg_stall)
    l.ori   r7, r7, lo(msg_stall)
    l.jal   uart_puts
    l.nop
    l.j     hang
    l.nop
9:  l.mfspr r3, r0, 0xc80c
    l.andi  r3, r3, 1
    l.sfeqi r3, 0
    l.bf    8b
    l.nop
    SETSPR  0xc800, 0
    SETSPR  0xc80c, 0
    SETSPR  0xa804, 0x00800800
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
msg_1: .asciz "overlay: palette and pixels made\n"
msg_pal: .asciz "overlay: palette word 1 read back\n"
msg_bad: .asciz "overlay: palette word 1 wrong, read "
msg_stall: .asciz "overlay: frame did not finish\n"
msg_2: .asciz "overlay: frame sent, backlight on\n"
    .balign 4
# the panel's commands (copied from 04-screen-frame.S; screen.md, "Set-up")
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
