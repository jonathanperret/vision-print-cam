# cpu.md "Caches": a routine rewritten in RAM. Without emptying the instruction cache, then with.
    .include "macros.inc"
    .section .text
    .global _start
    .equ CODE, 0x02100000
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   dcache_on
    li      r10, CODE
    l.addi  r3, r0, 1
    l.jal   patch
    l.jalr  r10
    l.ori   r4, r11, 0
    li      r3, s1
    l.jal   show
    l.addi  r3, r0, 2
    l.jal   patch
    l.jalr  r10
    l.ori   r4, r11, 0
    li      r3, s2
    l.jal   show
    li      r3, CODE                 # cpu.md: write back, off, empty, on
    l.addi  r4, r0, 32
    l.jal   dflush
    l.ori   r3, r0, 0x2000
    l.mfspr r4, r3, 0
    l.andi  r5, r4, 0xfffe
    l.mtspr r3, r5, 0
    l.mtspr r0, r0, 0x2008
    l.mtspr r3, r4, 0
    l.jalr  r10
    l.ori   r4, r11, 0
    li      r3, s3
    l.jal   show
1:  l.j     1b
patch:                               # CODE: l.addi r11, r0, r3 ; l.jr r9
    push
    l.ori   r20, r3, 0
    li      r31, 0x9d600000          # l.addi r11,r0,0
    l.or    r31, r31, r20
    l.sw    0(r10), r31
    li      r31, 0x44004800          # l.jr r9
    l.sw    4(r10), r31
    li      r3, CODE
    l.addi  r4, r0, 32
    l.jal   dflush
    pop
    ret
    str     s1, "first version returns "
    str     s2, "rewritten, cache not emptied, returns "
    str     s3, "after emptying returns "
