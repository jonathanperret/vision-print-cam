# Printing for the tests of sensors-jpeg (uses vpc.inc's uart_puts and uart_hex).
# sj_show: r7 = label (NUL-terminated), r3 = value: prints "label: 8 hex digits".
# Uses r3..r7 and the stack; r3 and r24..r28 are kept.
sj_show:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.jal   uart_puts
    l.nop
    l.lwz   r3, 4(r1)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(sj_nl)
    l.ori   r7, r7, lo(sj_nl)
    l.jal   uart_puts
    l.nop
    l.lwz   r3, 4(r1)                 # r3 as it was
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

    .section .bytes, "a"
sj_nl: .asciz "\n"
    .text
