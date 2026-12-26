# First piece, loaded to on-chip RAM 0 by the header's code: clocks and RAM chip from ram.md.
    .include "macros.inc"
    .section .text
    .global _start, ramstart
_start:
ramstart:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    # before it: clocks (ram.md "Before it")
    l.mfspr r31, r0, 0x8868
    li      r30, ~(3 << 13)
    l.and   r31, r31, r30
    l.ori   r31, r31, 2 << 13
    l.mtspr r0, r31, 0x8868
    l.addi  r3, r0, 20
    l.jal   turns
    l.mfspr r31, r0, 0x8868
    li      r30, ~(0x1f << 23)
    l.and   r31, r31, r30
    li      r30, 8 << 23
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x8868
    bis     0x8868, 1 << 22
    l.addi  r3, r0, 500
    l.jal   turns
    wr      0x880c, 0x5500
    bis     0x8848, 1 << 24
    wr      0x9800, 0x700
    wr      0x9808, 0x3fff
    wr      0x9804, 0
    bis     0x9800, 1
1:  rd      r31, 0x9804
    l.sfleui r31, 16
    l.bf    1b
    wr      0x885c, 0x112a8800
    wr      0x8858, 0x1123
    wr      0x8864, 0x0bebc200
    wr      0x8860, 0x1623
    l.mfspr r31, r0, 0x884c
    li      r30, ~0xff
    l.and   r31, r31, r30
    l.ori   r31, r31, 1
    l.mtspr r0, r31, 0x884c
    bis     0x8848, 3
    l.addi  r3, r0, 500
    l.jal   turns
    # the pins
    l.addi  r4, r0, 0
2:  l.addi  r5, r0, 1
    l.addi  r6, r4, 14
    l.sll   r6, r5, r6
    l.sll   r5, r5, r4
    rd      r31, 0x8288
    l.or    r31, r31, r6
    wrr     r31, 0x8288
    l.or    r31, r31, r5
    wrr     r31, 0x8288
    rd      r31, 0x8280
    l.or    r31, r31, r6
    wrr     r31, 0x8280
    l.addi  r4, r4, 1
    l.sfltsi r4, 13
    l.bf    2b
    # the controller
    bic     0x8884, 1
    l.addi  r3, r0, 100
    l.jal   turns
    bis     0x8884, 1
    l.addi  r3, r0, 1000
    l.jal   turns
    .ifndef SKIPCAL
3:  rd      r4, 0xf818
    l.addi  r5, r0, 0               # any bit set
    .irp bit, 15, 23, 31
    li      r6, 1 << \bit
    l.and   r6, r4, r6
    l.sfeqi r6, 0
    l.bf    4f
    l.addi  r5, r0, 1
    li      r6, 7 << (\bit - 7 - 0)
4:
    .endr
    l.sfeqi r5, 0
    l.bf    5f
    .irp bit, 15, 23, 31
    li      r6, 1 << \bit
    l.and   r6, r4, r6
    l.sfeqi r6, 0
    l.bf    6f
    li      r6, 1 << (\bit - 7)     # field 10:8 for bit 15, 18:16 for 23, 26:24 for 31
    l.add   r4, r4, r6
6:
    .endr
    wrr     r4, 0xf818
    l.j     3b
5:  li      r3, 10000
    l.jal   turns
    rd      r4, 0xf818
    li      r5, (1 << 15) | (1 << 23) | (1 << 31)
    l.and   r5, r4, r5
    l.sfnei r5, 0
    l.bf    3b
    .endif
    li      r4, table
    l.addi  r5, r0, 23
7:  l.lwz   r6, 0(r4)               # register
    l.lwz   r7, 4(r4)               # value
    l.mtspr r6, r7, 0
    l.addi  r4, r4, 8
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    7b
    li      r5, 1000000
8:  rd      r4, 0xf860
    l.sfeqi r4, 3
    l.bf    9f
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    8b
9:  l.mfspr r31, r0, 0xf8ac
    li      r30, ~(3 << 13)
    l.and   r31, r31, r30
    l.mtspr r0, r31, 0xf8ac
    # results for the main program, at on-chip 0x3000
    rd      r4, 0xf860
    l.sw    0x3000(r0), r4
    rd      r4, 0xf844
    l.sw    0x3004(r0), r4
    rd      r4, 0xf848
    l.sw    0x3008(r0), r4
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    ret
turns:                               # five instructions a turn
    l.addi  r3, r3, -1
    l.nop
    l.sfnei r3, 0
    l.bf    turns
    l.nop
    ret
    .balign 4
table:
    .word 0xf804,0x80000001, 0xf828,0x0140752b, 0xf82c,0x191, 0xf830,0x24b, 0xf834,0x30d40, 0xf838,0x186a0
    .word 0xf868,0x7536, 0xf86c,0x10, 0xf870,0x7534, 0xf874,0x186a6, 0xf878,0x10, 0xf87c,0x7534
    .word 0xf858,0x0008000b, 0xf85c,0x0103000c, 0xf864,0x80030d40, 0xf83c,0x8019, 0xf810,0x000f0003, 0xf884,0x408a
    .word 0xf880,0x01070007, 0xf8a4,0, 0xf890,0xc9, 0xf894,5, 0xf800,1
