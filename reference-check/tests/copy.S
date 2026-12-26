# Copy channels, rotation engine, packer (0xd000): copy.md.
    .include "macros.inc"
    .section .text
    .global _start
    .equ SRC, 0x02100000
    .equ DST, 0x02140000
    .equ ROT, 0x02180000
    .equ PK,  0x021c0000
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   dcache_on
    # pattern: word i = i
    li      r10, SRC
    l.addi  r12, r0, 0
1:  l.sw    0(r10), r12
    l.addi  r10, r10, 4
    l.addi  r12, r12, 1
    l.sfltsi r12, 1024
    l.bf    1b
    li      r3, SRC
    l.addi  r4, r0, 4096
    l.jal   dflush
    li      r3, DST
    l.addi  r4, r0, 4096
    l.jal   ddrop
    wr      0x8900, 8
    wr      0x8900, 1
    wr      0x8904, SRC
    wr      0x8908, DST
    wr      0x890c, 4095
2:  rd      r31, 0x8900
    l.andi  r31, r31, 2
    l.sfeqi r31, 0
    l.bf    2b
    li      r3, DST
    l.addi  r4, r0, 4096
    l.jal   ddrop
    li      r10, DST
    l.lwz   r4, 4092(r10)
    li      r3, s1
    l.jal   show
    # rotation engine: an 8 x 8 byte plane (one plane, bit 1), quarter turn left
    li      r10, SRC
    l.addi  r12, r0, 0
3:  l.sb    0(r10), r12             # byte value = y*8+x in a 64 byte-pitch source of 8 rows
    l.addi  r10, r10, 1
    l.addi  r12, r12, 1
    l.sfltsi r12, 512
    l.bf    3b
    li      r3, SRC
    l.addi  r4, r0, 512
    l.jal   dflush
    li      r3, ROT
    l.addi  r4, r0, 512
    l.jal   ddrop
    bic     0x8844, 4
    wr      0x898c, 3
    wr      0x89a8, 1
    wr      0x89a0, (7 << 16) | 7
    wr      0x8990, SRC
    wr      0x8994, SRC
    wr      0x8998, ROT
    wr      0x899c, ROT + 0x400
    wr      0x89a4, ((32 / 4) << 16) | (64 / 4)
    wr      0x898c, 0x80000003
    l.jal   ticks
    l.ori   r14, r11, 0
4:  rd      r31, 0x89a8
    l.andi  r31, r31, 1
    l.sfnei r31, 0
    l.bf    5f
    l.jal   ticks
    l.sub   r31, r11, r14
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 3300
    l.bf    4b
    print   rto
5:  wr      0x89a8, 1
    li      r3, ROT
    l.addi  r4, r0, 512
    l.jal   ddrop
    li      r10, ROT
    print   s2
    l.lwz   r3, 0(r10)          # first line of result: last column of source, 7,15,23,31
    l.jal   puthex
    l.lwz   r3, 4(r10)
    l.jal   puthex
    l.lwz   r3, 32(r10)         # second line: column 6
    l.jal   puthex
    l.jal   nl
    # packer: 1024 bytes of f9
    li      r10, SRC
    li      r12, 0xf9f9f9f9
    l.addi  r13, r0, 256
6:  l.sw    0(r10), r12
    l.addi  r10, r10, 4
    l.addi  r13, r13, -1
    l.sfnei r13, 0
    l.bf    6b
    li      r3, SRC
    l.addi  r4, r0, 1024
    l.jal   dflush
    li      r3, PK
    l.addi  r4, r0, 64
    l.jal   ddrop
    bic     0x8844, 2
    wr      0xd018, 1
    wr      0xd000, SRC
    wr      0xd004, 256
    wr      0xd008, PK
    wr      0xd010, 16
    wr      0xd014, 3
    bis     0xd018, 2
7:  rd      r31, 0xd014
    l.andi  r31, r31, 3
    l.sfeqi r31, 0
    l.bf    7b
8:  rd      r31, 0xd018
    l.andi  r31, r31, 2
    l.sfnei r31, 0
    l.bf    8b
    li      r3, PK
    l.addi  r4, r0, 64
    l.jal   ddrop
    rd      r4, 0xd00c
    li      r3, s3
    l.jal   show
    li      r10, PK
    l.lwz   r4, 0(r10)
    li      r3, s4
    l.jal   show
    print   done
9:  l.j     9b
    str     s1, "copied, last word (000003ff) "
    str     rto, "rotation timeout\n"
    str     s2, "rotated words "
    str     s3, "packed words (1) "
    str     s4, "packed word (f9ff03ff: bytes ff 03 f9 ff) "
    str     done, "copy: done\n"
