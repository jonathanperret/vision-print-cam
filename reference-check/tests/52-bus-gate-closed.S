# MISTAKE test: the power chip read and written with the bus clock gate closed.
# The clock and the alarm of the power chip (power.md, "The clock", "Alarm"): set the clock,
# read it back, set the alarm 5 s after it, arm it (register 58 bit 0 and 5), clear any old
# alarm (0x88e4 = 7), and wait up to 10 s for bit 1 of 0x88e0.
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .include "pup-util.inc"
    .include "pup-clock.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    PUTS    msg_start
    SETBITS 0x8840, 0x20000            # MISTAKE: the bus gate (bit 17) closed, no pm_on, no bus open

    # 1. read the clock
    l.ori   r3, r0, 0xe0
    l.jal   pup_read32
    l.nop
    l.or    r20, r3, r0
    PUTS    msg_c0
    PUTHEX  r20
    PUTS    msg_nl

    # 2. set it to 0x10000000, wait 2 s, read it back
    l.ori   r3, r0, 0xf0
    l.movhi r4, 0x1000
    l.jal   pup_write32
    l.nop
    DELAY_S 2
    l.ori   r3, r0, 0xe0
    l.jal   pup_read32
    l.nop
    l.or    r21, r3, r0
    PUTS    msg_c1
    PUTHEX  r21
    PUTS    msg_nl
    l.movhi r4, 0x1000
    l.sub   r25, r21, r4               # seconds since the set: 2 expected
    PUTS    msg_diff
    PUTHEX  r25
    PUTS    msg_nl

    # 3. the alarm: 5 s after the read
    l.addi  r22, r21, 5
    l.ori   r3, r0, 0x51
    l.or    r4, r22, r0
    l.jal   pup_write32
    l.nop
    l.ori   r3, r0, 0x50
    l.jal   pup_read32
    l.nop
    PUTS    msg_al
    PUTHEX  r3
    PUTS    msg_nl

    # 4. arm it: register 58 |= 21 (bits 0 and 5)
    l.ori   r3, r0, 0x58
    l.jal   pm_read
    l.nop
    l.ori   r4, r3, 0x21
    l.ori   r3, r0, 0x58
    l.jal   pm_write
    l.nop

    # 5. clear an old pending alarm, then wait for bit 1 of 0x88e0, 100 ms steps, 10 s at most
    SETSPR  0x88e4, 7
    l.ori   r23, r0, 0
2:  l.mfspr r3, r0, 0x88e0
    l.andi  r3, r3, 2
    l.sfnei r3, 0
    l.bf    3f
    l.nop
    l.sfgeui r23, 100
    l.bf    4f
    l.nop
    l.ori   r3, r0, 100
    l.jal   delay_ms
    l.nop
    l.addi  r23, r23, 1
    l.j     2b
    l.nop

3:  # pending: the clock must have reached the alarm time
    PUTS    msg_pend
    PUTHEX  r23
    PUTS    msg_ms100
    l.ori   r3, r0, 0xe0
    l.jal   pup_read32
    l.nop
    l.or    r24, r3, r0
    PUTS    msg_now
    PUTHEX  r24
    PUTS    msg_nl
    l.sfgeu r24, r22
    l.bf    5f
    l.nop
    PUTS    msg_fail
    l.j     9f
    l.nop
5:  PUTS    msg_pass
    l.j     9f
    l.nop

4:  PUTS    msg_nopend
    PUTS    msg_fail
9:  l.j     9b
    l.nop

    .section .bytes, "a"
msg_start: .asciz "power chip: bus gate closed (mistake test)\n"
msg_c0:    .asciz "clock before: "
msg_c1:    .asciz "clock after 2 s: "
msg_diff:  .asciz "difference (2 expected): "
msg_al:    .asciz "alarm set to (read back): "
msg_pend:  .asciz "alarm pending after "
msg_ms100: .asciz " x 100 ms\n"
msg_now:   .asciz "clock at the alarm: "
msg_nopend: .asciz "no alarm within 10 s\n"
msg_pass:  .asciz "PASS\n"
msg_fail:  .asciz "FAIL\n"
msg_nl:    .asciz "\n"
