# The seven keys on ADC channel 3 (docs/hardware/camera/keys.md; soc/adc.md, "One
# reading"). Reads the ladder about every 5 ms and prints each reading that moves
# by more than 3 counts, as 8 hex digits. No key: about 0x3fe. Keys: keys.md, "Values".
    .nodelay
    .include "vpc.inc"
    .include "kf-adc.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP                        # stack, interrupts off, watchdog, USB
    CLOCK_144
    UART_INIT
    l.jal   timer0_start              # time base for delay_ms
    l.nop
    l.movhi r7, hi(msg_start)
    l.ori   r7, r7, lo(msg_start)
    l.jal   uart_puts
    l.nop
    l.movhi r10, 0x0001               # last printed: out of range, so the first one prints
loop:
    l.ori   r3, r0, 3                 # channel 3: the keys
    l.jal   adc_read
    l.nop
    l.or    r11, r3, r0               # this reading
    l.sfltu r11, r10                  # reading < last?
    l.bf    1f
    l.nop
    l.sub   r12, r11, r10             # reading - last
    l.j     2f
    l.nop
1:  l.sub   r12, r10, r11             # last - reading
2:  l.sfgtui r12, 3                   # moved by more than 3 counts?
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
3:  l.ori   r3, r0, 5                 # every 5 ms
    l.jal   delay_ms
    l.nop
    l.j     loop
    l.nop

    .section .bytes, "a"
msg_start: .asciz "keys: ADC channel 3, a line when the reading moves by more than 3\n"
msg_nl:    .asciz "\n"
