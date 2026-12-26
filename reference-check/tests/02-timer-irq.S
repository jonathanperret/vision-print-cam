# Timer 1 interrupt at 100 Hz through vector 0x50 (interrupts.md, "Taking an
# interrupt, step by step"; timers.md, "A regular interrupt"). Ten ticks, then a
# message on the UART.
    .nodelay
    .include "vpc.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start              # timer 0 counts time (delay_ms not used here)
    l.nop
    # the stub at vector 0x50 is section .vec; vector base 0 in SPR 0x50
    SETSPR  0x0050, 0
    SETBITS 0x0018, 0x4000            # bit 14: vectors at the base in 0x50
    SETSPR  0x4800, 0                 # all lines off
    CLRBITS 0x4804, 0x2               # line 1 to vector 0x50
    # timer 1: gate open (bit 11 of 0x8840), 100 Hz with divider 128
    CLRBITS 0x8840, 0x800
    SETSPR  0x9810, 0x3809
    SETSPR  0x9814, 0
    SETSPR  0x9818, 11249             # 144e6 / 100 / 128 - 1
    SETSPR  0x98ac, 0x20              # acknowledge (bit 5)
    l.ori   r4, r0, 0x4d00            # tick count, written by the handler
    l.sw    0(r4), r0
    SETBITS 0x4800, 0x2               # line 1 on
    SETBITS 0x0018, 0x2               # bit 1: vector 0x50 allowed
    l.ori   r4, r0, 0x4d00            # (SETBITS uses r4: load it again)
2:  l.lwz   r3, 0(r4)                 # wait for ten ticks
    l.sfgesi r3, 10
    l.bf    2b
    l.nop
    CLRBITS 0x0018, 0x2
    CLRBITS 0x4800, 0x2
    SETSPR  0x9810, 0
    l.movhi r7, hi(msg)
    l.ori   r7, r7, lo(msg)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

# The handler: vector 0x50 gives nothing back, so it saves what it changes.
irq_handler:
    l.addi  r1, r1, -8
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.ori   r4, r0, 0x4d00
    l.lwz   r3, 0(r4)
    l.addi  r3, r3, 1
    l.sw    0(r4), r3
    l.ori   r3, r0, 0x20
    l.mtspr r0, r3, 0x98ac            # timer 1 status: acknowledge
    l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.addi  r1, r1, 8
    l.rfe

    .section .vec, "ax"
    l.j     irq_handler               # the stub: four words, 16 bytes
    l.nop
    l.nop
    l.nop

    .section .bytes, "a"
msg: .asciz "irq: 10 ticks of timer 1 at 100 Hz\n"
