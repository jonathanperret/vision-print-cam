# SD card, writing: the card's start as 20-sd-read.S, then sector 3 is written from
# on-chip RAM at 0x3000 (byte k = 11k + 0x40), read back into 0x3400 and compared.
# Use only a copy of a card image: the program writes to the card it is given.
    .nodelay
    .include "vpc.inc"
    .include "sdwd-sd.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    SDWD_SETUP
    l.jal   sdwd_init
    l.nop
    l.or    r11, r3, r0               # init status
    # the sector to write
    l.ori   r12, r0, 0
fill:
    l.ori   r16, r0, 0x3000
    l.add   r16, r16, r12
    l.muli  r18, r12, 11
    l.addi  r18, r18, 0x40
    l.andi  r18, r18, 0xff
    l.sb    0(r16), r18
    l.addi  r12, r12, 1
    l.sfltui r12, 512
    l.bf    fill
    l.nop
    # write it to block 3
    l.ori   r3, r0, 3
    l.ori   r4, r0, 0x3000
    l.jal   sdwd_write
    l.nop
    l.or    r13, r4, r0               # write status (0 = done)
    l.movhi r7, hi(msg_w)
    l.ori   r7, r7, lo(msg_w)
    l.or    r3, r13, r0
    l.jal   sdwd_show
    l.nop
    # read it back into 0x3400
    l.ori   r3, r0, 3
    l.ori   r4, r0, 0x3400
    l.jal   sdwd_read
    l.nop
    l.or    r14, r4, r0               # read status
    l.movhi r7, hi(msg_r)
    l.ori   r7, r7, lo(msg_r)
    l.or    r3, r14, r0
    l.jal   sdwd_show
    l.nop
    # compare
    l.ori   r12, r0, 0
    l.ori   r15, r0, 0
cmp:
    l.ori   r16, r0, 0x3400
    l.add   r16, r16, r12
    l.lbz   r17, 0(r16)
    l.muli  r18, r12, 11
    l.addi  r18, r18, 0x40
    l.andi  r18, r18, 0xff
    l.sfeq  r17, r18
    l.bf    1f
    l.nop
    l.addi  r15, r15, 1
1:  l.addi  r12, r12, 1
    l.sfltui r12, 512
    l.bf    cmp
    l.nop
    l.or    r3, r15, r0
    l.movhi r7, hi(msg_mis)
    l.ori   r7, r7, lo(msg_mis)
    l.jal   sdwd_show
    l.nop
    l.or    r3, r11, r13
    l.or    r3, r3, r14
    l.or    r3, r3, r15
    l.movhi r7, hi(msg_pass)
    l.ori   r7, r7, lo(msg_pass)
    l.sfeqi r3, 0
    l.bf    2f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
2:  l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_w:   .asciz "write status (0 = done): "
msg_r:   .asciz "read-back status (0 = done): "
msg_mis: .asciz "mismatched bytes (of 512): "
msg_pass: .asciz "PASS\n"
msg_fail: .asciz "FAIL\n"
    .balign 4
    .text
