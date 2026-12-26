# Start the RAM chip (lib/ram.inc, from docs/hardware/soc/ram.md), read what the
# chip says of itself, then check all 4 MiB at 0x02000000 with a pattern.
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.movhi r7, hi(msg_start)
    l.ori   r7, r7, lo(msg_start)
    l.jal   uart_puts
    l.nop
    RAM_START
    # ram.md step 5: a 4 MiB chip gives 0d in bits 4:0 of f844 and 1 in bits 4:3 of f848
    l.movhi r7, hi(msg_ans)
    l.ori   r7, r7, lo(msg_ans)
    l.jal   uart_puts
    l.nop
    l.mfspr r3, r0, 0xf844
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    l.mfspr r3, r0, 0xf844
    l.andi  r3, r3, 0x1f
    l.sfeqi r3, 0x0d
    l.bf    14f
    l.nop
    l.movhi r7, hi(msg_notfour)
    l.ori   r7, r7, lo(msg_notfour)
    l.jal   uart_puts
    l.nop
    l.j     15f
    l.nop
14: l.movhi r7, hi(msg_fourok)
    l.ori   r7, r7, lo(msg_fourok)
    l.jal   uart_puts
    l.nop
15:
    # write i = address ^ 0xa5a5a5a5 to all 4 MiB, then read it back
    l.movhi r10, 0x0200               # base 0x02000000
    l.movhi r11, 0x0240               # end 0x02400000, exclusive
    l.or    r12, r10, r0              # pointer
    l.movhi r13, 0xa5a5
    l.ori   r13, r13, 0xa5a5
9:  l.xor   r3, r12, r13
    l.sw    0(r12), r3
    l.addi  r12, r12, 4
    l.sfltu r12, r11
    l.bf    9b
    l.nop
    l.or    r12, r10, r0
10: l.lwz   r3, 0(r12)
    l.xor   r4, r12, r13
    l.sfne  r3, r4
    l.bf    11f
    l.nop
    l.addi  r12, r12, 4
    l.sfltu r12, r11
    l.bf    10b
    l.nop
    l.movhi r7, hi(msg_ok)
    l.ori   r7, r7, lo(msg_ok)
    l.j     12f
    l.nop
11: l.or    r3, r12, r0               # first bad address
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_bad)
    l.ori   r7, r7, lo(msg_bad)
    l.jal   uart_puts
    l.nop
    l.j     13f
    l.nop
12: l.jal   uart_puts
    l.nop
13: l.j     13b
    l.nop

    .section .bytes, "a"
msg_start: .asciz "ram: starting the RAM chip\n"
msg_ans:   .asciz "ram: f844 = "
msg_nl:    .asciz "\n"
msg_ok:    .asciz "ram: 4 MiB check ok\n"
msg_bad:   .asciz " <- ram: first bad address\n"
msg_notfour: .asciz "ram: f844 is not the 4 MiB answer (0d)\n"
msg_fourok:  .asciz "ram: the chip answers as a 4 MiB chip\n"
