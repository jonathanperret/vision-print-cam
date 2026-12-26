# Item 2 (partial): timer 1 interrupt, vector 0x50, handler counts into PSRAM 0x02110000.
# The handler's own work is what the screen would have shown; the count is read back with --dump.
    .nodelay
    .macro LI r, v
    l.movhi \r, hi(\v)
    l.ori   \r, \r, lo(\v)
    .endm
    .section .text
    .global _start
_start:
    l.movhi r0, 0
    LI      r1, 0x02400000
    l.mfspr r3, r0, 0x0018        # interrupts off first
    l.addi  r4, r0, -7
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x0018
    LI      r3, 0x02110000        # counter = 0
    l.sw    0(r3), r0
    # vector stub at 0x50: l.j handler (word 0080002c)
    LI      r3, 0x0080002c
    l.sw    0x50(r0), r3
    l.mtspr r0, r0, 0x0050        # vectors at base 0
    # timer 1: clock gate open (bit 11 of 0x8840), period 48000 turns (0.5 ms), control bits 0 and 3
    l.mfspr r3, r0, 0x8840
    LI      r4, 0xfffff7ff
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x8840
    LI      r3, 0xbb7f
    l.mtspr r0, r3, 0x9818        # period
    l.mtspr r0, r0, 0x9814        # count = 0
    LI      r3, 0x30
    l.mtspr r0, r3, 0x98ac        # status
    l.addi  r3, r0, 9
    l.mtspr r0, r3, 0x9810        # control: bit 0 and bit 3
    # interrupt controller: line 1 to vector 0x50, on
    l.mfspr r3, r0, 0x4804
    l.addi  r4, r0, -3
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x4804
    l.mfspr r3, r0, 0x4800
    l.ori   r3, r3, 2
    l.mtspr r0, r3, 0x4800
    # SPR 0x18: bit 14 (vectors at base), bit 1 (vector 0x50 let in)
    l.mfspr r3, r0, 0x0018
    LI      r4, 0x4002
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x0018
main:
    LI      r3, 0x00050005        # feed the watchdog
    l.mtspr r0, r3, 0x880c
    l.j     main
    l.nop

    .org 0x100                    # handler at 0x02000100
handler:
    l.addi  r1, r1, -16
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.sw    8(r1), r5
    l.sw    12(r1), r9
    l.addi  r4, r0, 0x20
    l.mtspr r0, r4, 0x98ac        # acknowledge timer 1 (bit 5 of its status)
    LI      r3, 0x02110000
    l.lwz   r4, 0(r3)
    l.addi  r4, r4, 1
    l.sw    0(r3), r4
    l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.lwz   r5, 8(r1)
    l.lwz   r9, 12(r1)
    l.addi  r1, r1, 16
    l.rfe
    l.nop
