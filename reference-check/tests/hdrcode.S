# The header's code, docs/hardware/soc/boot.md "Code before the load" (the page's listing, the routine's
# address set to this stage's).
    .nodelay
    .section .text
    .global _start
_start:
    l.sw    -12(r1), r14
    l.sw    -8(r1), r10
    l.sw    -4(r1), r9
    l.addi  r1, r1, -16
    l.addi  r10, r3, 0
    l.ori   r14, r4, 0
    l.addi  r3, r10, 24
    l.jalr  r10
    .word   0x00000000
    .word   1
    .word   16
    .word   0
    l.movhi r7, hi(0x0000)
    l.ori   r7, r7, lo(0x0000)
    l.jalr  r7
    l.ori   r11, r0, 0
    l.lwz   r9, 12(r1)
    l.lwz   r10, 8(r1)
    l.lwz   r14, 4(r1)
    l.addi  r1, r1, 16
    l.jr    r9
