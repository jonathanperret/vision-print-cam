# power.md has two orders for the power chip's bus: the "Bus" section clears bit 17
# of 0x8840 (the bus's clock gate) once, before any command; the "Turning on" table
# writes registers 40, 42 and 44 through the bus in steps 3 to 5 and only opens the gate
# in step 6. This program tries both: with the gate closed, then open. It reads back
# register 40 each time and prints what it saw. The lib routines are pm_write and pm_read.
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    # 1. the gate is as the reset leaves it: closed (bit 17 set) for this test
    SETBITS 0x8840, 0x20000
    SETBITS 0x88e0, 0x40              # step 2: bit 6 of 0x88e0
    l.movhi r7, hi(msg_a)
    l.ori   r7, r7, lo(msg_a)
    l.jal   uart_puts
    l.nop
    l.ori   r3, r0, 0x40
    l.ori   r4, r0, 0x06
    l.jal   pm_write                  # step 3: 40 = 06, with the gate closed
    l.nop
    l.ori   r3, r0, 0x40
    l.jal   pm_read
    l.nop
    l.jal   uart_hex                  # r3: what was read back
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    # 2. now open the gate, as the "Bus" section says, and write it again
    CLRBITS 0x8840, 0x20000
    l.movhi r7, hi(msg_b)
    l.ori   r7, r7, lo(msg_b)
    l.jal   uart_puts
    l.nop
    l.ori   r3, r0, 0x40
    l.ori   r4, r0, 0x06
    l.jal   pm_write
    l.nop
    l.ori   r3, r0, 0x40
    l.jal   pm_read
    l.nop
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_a:  .asciz "bus with the gate closed: 40 reads "
msg_b:  .asciz "bus with the gate open:   40 reads "
msg_nl: .asciz "\n"
