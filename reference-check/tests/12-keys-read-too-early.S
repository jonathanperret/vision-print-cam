# MISTAKE TEST, from 10-keys-adc.S: the result is read at once after the start,
# without waiting for busy (bit 6) to clear. The reference says the busy bit goes up
# a few instructions after the start, and the result is the old one until the
# conversion ends (adc.md, "One reading", step 4; registers.md, 0x9170).
    .nodelay
    .include "vpc.inc"
    .set KF_NO_BUSY, 1
    .include "kf-adc.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    l.movhi r7, hi(msg_start)
    l.ori   r7, r7, lo(msg_start)
    l.jal   uart_puts
    l.nop
    l.movhi r10, 0x0001
loop:
    l.ori   r3, r0, 3
    l.jal   adc_read
    l.nop
    l.or    r11, r3, r0
    l.sfltu r11, r10
    l.bf    1f
    l.nop
    l.sub   r12, r11, r10
    l.j     2f
    l.nop
1:  l.sub   r12, r10, r11
2:  l.sfgtui r12, 3
    l.bnf   3f
    l.nop
    l.or    r10, r11, r0
    l.or    r3, r11, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
3:  l.ori   r3, r0, 5
    l.jal   delay_ms
    l.nop
    l.j     loop
    l.nop

    .section .bytes, "a"
msg_start: .asciz "keys, result read too early (mistake test)\n"
msg_nl:    .asciz "\n"
