# Watchdog, not fed (clocks-power.md, "Watchdog"): started with time 4 (the page: 0.46 s),
# then nothing for 3 s. Expected: the chip restarts at about 0.46 s, so the last line
# below is never printed. Run with and without --restart and see what the emulator does.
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
    l.movhi r7, hi(m_go)
    l.ori   r7, r7, lo(m_go)
    l.jal   uart_puts
    l.nop
    SETSPR  0x880c, 0x50004           # start, time 4, and no feeding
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
m_go:    .asciz "started, not fed\n"
m_alive: .asciz "still running after 3 s: the watchdog did not fire\n"
    .balign 4
    .text
