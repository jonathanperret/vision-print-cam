# Macros of the power-usb-printer group (50-59). Uses r3, r4, r7 as the macros say.
.macro PUTS lbl                        # print a NUL-terminated string (uart_puts, r7)
    l.movhi r7, hi(\lbl)
    l.ori   r7, r7, lo(\lbl)
    l.jal   uart_puts
    l.nop
.endm

.macro PUTHEX reg                      # print a register as 8 hex digits (uart_hex, r3)
    l.or    r3, \reg, r0
    l.jal   uart_hex
    l.nop
.endm

.macro WAIT_US n                       # about n microseconds at 144 MHz (8 cycles a turn)
    WAIT_TURNS (\n*18)
.endm

.macro DELAY_S n                       # n seconds, in 100 ms steps (delay_ms is good to about 500 ms)
    l.ori   r23, r0, (\n*10)
7:  l.ori   r3, r0, 100
    l.jal   delay_ms
    l.nop
    l.addi  r23, r23, -1
    l.sfnei r23, 0
    l.bf    7b
    l.nop
.endm
