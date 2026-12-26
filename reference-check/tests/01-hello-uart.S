# Hello over the UART, from on-chip RAM (uart.md; clocks-power.md for the clock;
# boot.md for what to switch off first). Prints one line and stops.
    .nodelay
    .include "vpc.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP                        # stack, interrupts off, watchdog, USB
    CLOCK_144                         # 144 MHz: the UART divider is for it
    UART_INIT
    l.movhi r7, hi(msg)
    l.ori   r7, r7, lo(msg)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg: .asciz "hello from the reference\n"
