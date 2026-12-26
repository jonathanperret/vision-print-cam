# Exception, bus error (cpu.md, "Exceptions"): reading SPR 0x0003, which has no register
# (vector 0x20, the exception comes at the instruction after the read). The handler
# prints 0x0040 and the two addresses to compare it with (the read, and the next
# instruction), moves 0x0040 back to the read if it names it (so as not to read again),
# and returns with l.rfe. Vector stub in .vecx at 0x20.
    .nodelay
    .include "vpc.inc"
    .include "sdwd-sd.inc"
    .section .vecx, "ax"
    .org    0x20
    l.j     h_bus
    l.nop
    l.nop
    l.nop
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    SETSPR  0x0050, 0
    SETBITS 0x0018, 0x4000
    l.movhi r7, hi(m_before)
    l.ori   r7, r7, lo(m_before)
    l.jal   uart_puts
    l.nop
read_at:
    l.mfspr r3, r0, 0x0003            # no such register
    l.movhi r7, hi(m_after)
    l.ori   r7, r7, lo(m_after)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

h_bus:
    l.addi  r1, r1, -16
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.sw    8(r1), r7
    l.sw    12(r1), r9
    l.mfspr r3, r0, 0x40
    l.movhi r7, hi(m_saved)
    l.ori   r7, r7, lo(m_saved)
    l.jal   sdwd_show
    l.nop
    l.movhi r3, hi(read_at)
    l.ori   r3, r3, lo(read_at)
    l.movhi r7, hi(m_read)
    l.ori   r7, r7, lo(m_read)
    l.jal   sdwd_show
    l.nop
    l.mfspr r3, r0, 0x40
    l.movhi r4, hi(read_at)
    l.ori   r4, r4, lo(read_at)
    l.sfne  r3, r4
    l.bf    1f
    l.nop
    l.addi  r3, r3, 4                 # it named the read: go on at the next instruction
    l.mtspr r0, r3, 0x40
1:  l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.lwz   r7, 8(r1)
    l.lwz   r9, 12(r1)
    l.addi  r1, r1, 16
    l.rfe

    .section .bytes, "a"
m_before: .asciz "before the read of SPR 0x0003\n"
m_after:  .asciz "back after the read\n"
m_saved:  .asciz "handler: 0x0040 = "
m_read:   .asciz "   the address of the read = "
    .balign 4
    .text
