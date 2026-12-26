# Watchdog, time 0 (clocks-power.md: "0 to 3 are shorter, not timed"), not fed for 3 s.
# Prints what the register reads, then the same wait as 26. The page does not give the
# length of time 0, so the last line says only whether the camera restarted before it.
    .nodelay
    .include "vpc.inc"
    .include "sdwd-sd.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    SETSPR  0x880c, 0x50000           # start, time 0, not fed
    l.mfspr r3, r0, 0x880c
    l.movhi r7, hi(m_read)
    l.ori   r7, r7, lo(m_read)
    l.jal   sdwd_show
    l.nop
    l.ori   r3, r0, 3000
    l.jal   delay_ms
    l.nop
    l.movhi r7, hi(m_alive)
    l.ori   r7, r7, lo(m_alive)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
m_read:  .asciz "register after the start: "
m_alive: .asciz "still running after 3 s\n"
    .balign 4
    .text
