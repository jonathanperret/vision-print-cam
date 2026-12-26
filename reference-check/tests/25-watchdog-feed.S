# Watchdog, fed (clocks-power.md, "Watchdog"): started with time 4 (0.46 s), fed every 100 ms
# for 3 s, then stopped. Prints the register after the start and after the stop.
# Expected: all the messages, the camera does not reset.
    .nodelay
    .include "vpc.inc"
    .include "sdwd-sd.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP                        # watchdog stopped first
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    SETSPR  0x880c, 0x50004           # start, time 4
    l.mfspr r3, r0, 0x880c
    l.movhi r7, hi(m_read)
    l.ori   r7, r7, lo(m_read)
    l.jal   sdwd_show
    l.nop
    l.ori   r14, r0, 30
feed:
    l.ori   r3, r0, 100
    l.jal   delay_ms
    l.nop
    SETSPR  0x880c, 0x50004           # feed
    l.addi  r14, r14, -1
    l.sfnei r14, 0
    l.bf    feed
    l.nop
    l.movhi r7, hi(m_fed)
    l.ori   r7, r7, lo(m_fed)
    l.ori   r3, r0, 3
    l.jal   sdwd_show
    l.nop
    SETSPR  0x880c, 0x5500            # stop
    l.mfspr r3, r0, 0x880c
    l.movhi r7, hi(m_stop)
    l.ori   r7, r7, lo(m_stop)
    l.jal   sdwd_show
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
m_read: .asciz "register after the start (bit 4 = running): "
m_fed:  .asciz "seconds fed, camera still running: "
m_stop: .asciz "register after the stop: "
    .balign 4
    .text
