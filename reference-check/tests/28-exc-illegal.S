# Exception, illegal instruction (cpu.md, "Exceptions"): l.adrp raises vector 0x70. The
# handler (at 0x70, from the vector base 0x0050 = 0, bit 14 of 0x0018 set) prints the saved
# address in 0x0040, checks it against the address of the l.adrp, adds 4 to 0x0040 to skip
# the instruction, and returns with l.rfe. The stub at 0x70 lives in the .vecx section,
# which the program's own build places at address 0 (see the notes).
    .nodelay
    .include "vpc.inc"
    .include "sdwd-sd.inc"
    .section .vecx, "ax"
    .org    0x70
    l.j     h_ill
    l.nop
    l.nop
    l.nop
    .section .text
    .global _start
_start:
    BASE_SETUP                        # stack, interrupts off, watchdog stopped, USB detached
    CLOCK_144
    UART_INIT
    SETSPR  0x0050, 0                 # vector base: 0
    SETBITS 0x0018, 0x4000            # vectors come from the base (bit 14)
    l.movhi r7, hi(m_before)
    l.ori   r7, r7, lo(m_before)
    l.jal   uart_puts
    l.nop
adrp_at:
    l.adrp  r3, 0                     # not an instruction of this CPU: vector 0x70
    l.movhi r7, hi(m_after)
    l.ori   r7, r7, lo(m_after)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

h_ill:
    l.addi  r1, r1, -16
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.sw    8(r1), r7
    l.sw    12(r1), r9
    l.mfspr r3, r0, 0x40              # saved address
    l.movhi r7, hi(m_saved)
    l.ori   r7, r7, lo(m_saved)
    l.jal   sdwd_show
    l.nop
    l.movhi r3, hi(adrp_at)
    l.ori   r3, r3, lo(adrp_at)
    l.movhi r7, hi(m_expect)
    l.ori   r7, r7, lo(m_expect)
    l.jal   sdwd_show
    l.nop
    l.mfspr r3, r0, 0x40
    l.addi  r3, r3, 4                 # past the instruction
    l.mtspr r0, r3, 0x40
    l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.lwz   r7, 8(r1)
    l.lwz   r9, 12(r1)
    l.addi  r1, r1, 16
    l.rfe

    .section .bytes, "a"
m_before: .asciz "before l.adrp\n"
m_after:  .asciz "back after l.adrp (the handler skipped it)\n"
m_saved:  .asciz "handler: 0x0040 = "
m_expect: .asciz "   the address of l.adrp = "
    .balign 4
    .text
