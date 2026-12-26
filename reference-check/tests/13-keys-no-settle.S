# MISTAKE TEST: the channel is changed with no wait for the input to settle. The
# reference says channel 3 read right after channel 9 gives wrong values unless it
# waits (adc.md: "channel 3 after channel 9 read right with 5 ... and wrong with none").
# Each round reads channel 9 (battery) and then channel 3, and prints the channel 3
# reading, for 60 rounds; then "done". Hold a key to see whether the keys read right.
    .nodelay
    .include "vpc.inc"
    .set KF_NO_SETTLE, 1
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
    l.ori   r13, r0, 60               # rounds left
loop:
    l.ori   r3, r0, 9                 # battery: moves the converter to another channel
    l.jal   adc_read
    l.nop
    l.ori   r3, r0, 3                 # the keys, straight after it
    l.jal   adc_read
    l.nop
    l.jal   uart_hex                  # print the channel 3 reading
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    l.addi  r13, r13, -1
    l.sfnei r13, 0
    l.bf    loop
    l.nop
    l.movhi r7, hi(msg_done)
    l.ori   r7, r7, lo(msg_done)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_start: .asciz "keys read straight after channel 9 (mistake test)\n"
msg_nl:    .asciz "\n"
msg_done:  .asciz "done\n"
