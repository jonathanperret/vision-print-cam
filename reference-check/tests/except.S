# Exceptions: cpu.md "Exceptions", "What differs from the manual", memory-map.md "Registers".
    .include "macros.inc"
    .section .text
    .global _start
    .equ S3, 0x100
    .equ S4, 0x104
    .equ CNT70, 0x110
    .equ PC70,  0x114
    .equ CNT20, 0x118
    .equ PC20,  0x11c
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.sw    CNT70(r0), r0
    l.sw    CNT20(r0), r0
    li      r3, stub70
    l.addi  r4, r0, 0x70
    l.jal   copy16
    li      r3, stub20
    l.addi  r4, r0, 0x20
    l.jal   copy16
    wr      0x0050, 0
    bis     0x0018, 1 << 14
    # things the page says are skipped without a word
    li      r10, 0x02100001
    l.addi  r4, r0, 0x55
    l.lwz   r4, 0(r10)          # unaligned load: register keeps 0x55
    li      r3, s1
    l.jal   show
    l.addi  r4, r0, 7
    l.sys   1
    l.trap  1
    li      r3, s2
    l.jal   show
    l.addi  r3, r0, 5
    l.div   r4, r3, r0
    rd      r12, 0x0018
    li      r3, s3
    l.jal   show
    l.ori   r4, r12, 0
    li      r3, s4
    l.jal   show
    # l.adrp: illegal instruction, vector 0x70
    .word   0x08600000          # l.adrp r3, 0
    print   after70
    l.lwz   r4, CNT70(r0)
    li      r3, s5
    l.jal   show
    l.lwz   r4, PC70(r0)
    li      r3, s6
    l.jal   show
    # a register that does not exist: value 65803200, then vector 0x20
    l.ori   r3, r0, 0x8ffc
here20:
    l.mfspr r12, r3, 0
next20:
    l.nop
    l.nop
    li      r3, s8
    l.ori   r4, r12, 0
    l.jal   show
    l.lwz   r4, CNT20(r0)
    li      r3, s9
    l.jal   show
    l.lwz   r4, PC20(r0)
    li      r3, s10
    l.jal   show
    li      r4, next20
    li      r3, s11
    l.jal   show
    print   m2
    # last: a load from nowhere stops the CPU
    li      r3, 0x7ffffff0
    l.lwz   r4, 0(r3)
    print   notstopped
1:  l.j     1b

copy16:
    .irp o, 0, 4, 8, 12
    l.lwz   r5, \o(r3)
    l.sw    \o(r4), r5
    .endr
    ret
    .balign 4
stub70:
    l.sw    S3(r0), r3
    l.movhi r3, hi(h70)
    l.ori   r3, r3, lo(h70)
    l.jr    r3
stub20:
    l.sw    S3(r0), r3
    l.movhi r3, hi(h20)
    l.ori   r3, r3, lo(h20)
    l.jr    r3
h70:
    l.sw    S4(r0), r4
    rd      r4, 0x0040
    l.sw    PC70(r0), r4
    l.addi  r4, r4, 4           # go past the refused instruction
    wrr     r4, 0x0040
    l.lwz   r4, CNT70(r0)
    l.addi  r4, r4, 1
    l.sw    CNT70(r0), r4
    l.lwz   r4, S4(r0)
    l.lwz   r3, S3(r0)
    l.rfe
h20:
    l.sw    S4(r0), r4
    rd      r4, 0x0040
    l.sw    PC20(r0), r4
    l.lwz   r4, CNT20(r0)
    l.addi  r4, r4, 1
    l.sw    CNT20(r0), r4
    l.lwz   r4, S4(r0)
    l.lwz   r3, S3(r0)
    l.rfe

    str     s1, "unaligned load leaves "
    str     s2, "after l.sys, l.trap r4 = "
    str     s3, "5 / 0 = "
    str     s4, "status after division "
    str     after70, "came back from l.adrp\n"
    str     s5, "vector 70 count "
    str     s6, "vector 70 saw 0040 = "
    str     s8, "missing register reads "
    str     s9, "vector 20 count "
    str     s10, "vector 20 saw 0040 = "
    str     s11, "instruction after the read is at "
    str     m2, "now a load from 7ffffff0\n"
    str     notstopped, "still running\n"
