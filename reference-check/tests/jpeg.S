# JPEG decode of a Pillow file, shown; then encode of that picture: jpeg.md. Tables from gen_jpeg.py.
# Loaded by the runner with --ram: 0x02200000 the file, 0x02210000 decode tables, 0x02211000 encode tables,
# 0x02212000 codes (AC0, AC1, DC0, DC1).
    .include "macros.inc"
    .include "jpeg_data.inc"
    .section .text
    .global _start
    .equ FILE, 0x02200000
    .equ DT, 0x02210000
    .equ ET, 0x02211000
    .equ EC, 0x02212000
    .equ DY, 0x02150000
    .equ DC, 0x02162c00
    .equ OUT, 0x02180000
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   dcache_on
    l.jal   reset_jpeg
    # --- decode
    li      r3, FILE + JLEN - 4
    l.andi  r3, r3, 0xfffc
    li      r3, FILE
    li      r4, JLEN + 64
    l.jal   dflush
    li      r3, DY
    li      r4, 115200
    l.jal   ddrop
    li      r3, DT
    li      r4, 0x66400
    li      r5, 796
    l.jal   bytes_copy
    wr      0xc000, 0x60000023
    wr      0xc004, 0
    wr      0xc00c, (320 << 16) | 240
    wr      0xc010, DY
    wr      0xc014, DC
    wr      0xc020, (FILE + CODED) & ~3
    wr      0xc024, 0
    wr      0xc028, 0
    wr      0xc02c, 8 * ((FILE + CODED) & 3)
    wr      0xc034, 0
    wr      0xc03c, 0x80000160
    wr      0xc04c, 0x349d2412
    wr      0xc078, (320 << 16) | 240
    wr      0xc07c, 0x10000
    wr      0xc080, 0x10000
    wr      0xc0c0, (320 << 16) | 320
    l.jal   ticks
    l.ori   r14, r11, 0
    wr      0xc000, 0x20000063
    l.jal   wait_jpeg
    rd      r4, 0xc040
    li      r3, s1
    l.jal   show
    bis     0xc000, 0x80
    wr      0xc000, 0
    wr      0xc0b0, 0xffc
    wr      0xc010, 0
    wr      0xc014, 0
    wr      0xc020, 0
    wr      0xc024, 0
    li      r3, DY
    li      r4, 115200
    l.jal   ddrop
    l.jal   screen_init
    li      r3, DY
    li      r4, DC
    li      r5, 0x52081
    l.jal   screen_frame
    l.jal   backlight_on
    print   m1
    # --- encode the decoded picture
    l.jal   reset_jpeg
    li      r3, ET
    li      r4, 0x66000
    li      r5, 588
    l.jal   bytes_copy
    li      r3, EC
    li      r4, 0x66800
    li      r5, 1024
    l.jal   bytes_copy
    li      r3, EC + 1024
    li      r4, 0x66c00
    li      r5, 64
    l.jal   bytes_copy
    li      r3, DY
    li      r4, 115200
    l.jal   dflush
    li      r3, OUT
    li      r4, 65536
    l.jal   ddrop
    wr      0xc000, 0x0440ec01
    wr      0xc00c, (320 << 16) | 240
    wr      0xc078, (320 << 16) | 240
    wr      0xc07c, 0x10000
    wr      0xc080, 0x10000
    wr      0xc03c, 0x80000055
    wr      0xc0b0, 0xffffffff
    wr      0xc030, 0x03000258
    wr      0xc010, OUT
    wr      0xc014, (OUT + 65536) | (3 << 28)
    wr      0xc020, DY
    wr      0xc024, DC
    bis     0xc000, 0x100
    wr      0xc0a4, 8
    wr      0xc0a4, 0x320
    l.jal   wait_jpeg
    rd      r4, 0xc040
    li      r3, s2
    l.jal   show
    rd      r4, 0xc01c
    li      r3, s3
    l.jal   show
    li      r3, OUT
    li      r4, 65536
    l.jal   ddrop
    li      r10, OUT
    l.lwz   r4, 0(r10)
    li      r3, s4
    l.jal   show
    print   done
9:  l.j     9b

reset_jpeg:
    push
    bic     0x4800, (1 << 16) | (1 << 22)
    bic     0x8840, 1 << 31
    bic     0x8880, 4
    l.addi  r3, r0, 1
    l.jal   delay_ms
    bis     0x8880, 4
    l.addi  r3, r0, 1
    l.jal   delay_ms
    wr      0xc000, 0
    wr      0xb800, 0
    li      r20, f8
    l.addi  r21, r0, 0
1:  l.lwz   r22, 0(r20)
    l.mtspr r21, r22, 0xc084
    l.addi  r20, r20, 4
    l.addi  r21, r21, 4
    l.sfltsi r21, 32
    l.bf    1b
    l.addi  r21, r0, 0
2:  l.lwz   r22, 0(r20)
    l.mtspr r21, r22, 0xc0c4
    l.addi  r20, r20, 4
    l.addi  r21, r21, 4
    l.sfltsi r21, 128
    l.bf    2b
    wr      0xc148, 0x22105105
    wr      0xc0b0, 0xffc
    pop
    ret
wait_jpeg:                          # bit 6 of c040, 200 ms
    l.mfspr r27, r0, 0x9804
1:  rd      r31, 0xc040
    l.andi  r31, r31, 0x40
    l.sfnei r31, 0
    l.bf    2f
    l.mfspr r31, r0, 0x9804
    l.sub   r31, r31, r27
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 6500
    l.bf    1b
    push
    print   jto
    pop
2:  ret
bytes_copy:                         # r3 from, r4 to, r5 count
1:  l.lbz   r31, 0(r3)
    l.sb    0(r4), r31
    l.addi  r3, r3, 1
    l.addi  r4, r4, 1
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
    ret

    .section .words, "a"
f8:
    .word 0x40000000,0x3ffa02ff,0x39f604ff,0x32f504ff,0x28f504ff,0x1df703ff,0x12fa0200,0x08fd0100
    .word 0x00000000,0x0001fd08,0x0002fa12,0xff03f71d,0xff04f528,0xff04f532,0xff04f639,0xff023ffa
    .word 0x00004000,0x00063dfd,0xfe0f37fc,0xfd192ffb,0xfc2424fc,0xfb2f19fd,0xfc370ffe,0xfd3d0600
    .word 0x40000000,0x3ffa02ff,0x39f604ff,0x32f504ff,0x28f504ff,0x1df703ff,0x12fa0200,0x08fd0100
    .word 0x00000000,0x0001fd08,0x0002fa12,0xff03f71d,0xff04f528,0xff04f532,0xff04f639,0xff023ffa
    str     s1, "decode c040 "
    str     m1, "shown\n"
    str     jto, "jpeg timeout\n"
    str     s2, "encode c040 "
    str     s3, "encode end c01c "
    str     s4, "output word 0 (ffd8ffxx) "
    str     done, "jpeg: done\n"
