# The tearing line (display.md, "Tearing, or when to send"; screen.md, "Timing"): the panel
# set up as in 04-screen-frame.S (command 35 00 turns the tearing line on), the controller
# told to look at it (0xa800 bit 5), then 30 events of bit 4 of 0xa804, each time-stamped
# with timer 0 (32768 Hz). Expected: one event every 624 ticks (19.04 ms).
    .nodelay
    .include "vpc.inc"
    .include "pm.inc"
    .include "panel.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop
    l.jal   pm_on
    l.nop
    l.jal   panel_reset
    l.nop
    l.jal   panel_init
    l.nop
    l.jal   panel_init_commands
    l.nop

    # display.md step 1: look at the tearing line, the compositor on, event 4 cleared
    SETSPR  0xa800, 0x31
    CLRBITS 0x8390, 0x8               # MISTAKE: PE3 back to a plain pin
    CLRBITS 0x8110, 0x8
    SETSPR  0xc800, 3
    SETSPR  0xa804, 0x00901000

    # 31 events; event i's time (timer 0 ticks, 15 bits) is stored at 0x3000 + 4 i
    l.ori   r20, r0, 0                # index
    l.movhi r23, 0x0000
    l.ori   r23, r23, 0x3000
1:  l.movhi r22, 0x0004               # about 0.1 s of waiting for each event
2:  l.mfspr r3, r0, 0xa804
    l.andi  r3, r3, 0x10              # bit 4: the tearing line went up
    l.sfnei r3, 0
    l.bf    3f
    l.nop
    l.addi  r22, r22, -1
    l.sfnei r22, 0
    l.bf    2b
    l.nop
    l.movhi r7, hi(msg_none)
    l.ori   r7, r7, lo(msg_none)
    l.jal   uart_puts
    l.nop
    l.or    r3, r20, r0
    l.jal   uart_hex
    l.nop
    l.j     hang
    l.nop
3:  l.mfspr r3, r0, 0x9804
    l.andi  r3, r3, 0x3fff
    l.slli  r4, r20, 2
    l.add   r4, r4, r23
    l.sw    0(r4), r3
    SETSPR  0xa804, 0x00001000        # acknowledge event 4 (bit 8 + 4)
    l.addi  r20, r20, 1
    l.sfltui r20, 31
    l.bf    1b
    l.nop

    # the intervals: (t[i+1] - t[i]) mod 16384, for 30 pairs; min, max and sum
    l.ori   r20, r0, 0
    l.ori   r24, r0, 0x7fff           # min
    l.ori   r25, r0, 0                # max
    l.ori   r26, r0, 0                # sum
4:  l.slli  r4, r20, 2
    l.add   r4, r4, r23
    l.lwz   r5, 0(r4)
    l.lwz   r6, 4(r4)
    l.sub   r8, r6, r5
    l.andi  r8, r8, 0x3fff
    l.sfltu r8, r24
    l.bnf   5f
    l.nop
    l.or    r24, r8, r0
5:  l.sfgtu r8, r25
    l.bnf   6f
    l.nop
    l.or    r25, r8, r0
6:  l.add   r26, r26, r8
    l.addi  r20, r20, 1
    l.sfltui r20, 30
    l.bf    4b
    l.nop
    l.movhi r7, hi(msg_iv)
    l.ori   r7, r7, lo(msg_iv)
    l.jal   uart_puts
    l.nop
    l.or    r3, r24, r0               # min, in ticks (hex)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_max)
    l.ori   r7, r7, lo(msg_max)
    l.jal   uart_puts
    l.nop
    l.or    r3, r25, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_sum)
    l.ori   r7, r7, lo(msg_sum)
    l.jal   uart_puts
    l.nop
    l.or    r3, r26, r0               # sum of 30 intervals; 30 x 624 = 0x4920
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
msg_1: .asciz "tear: panel set up, timing the tearing line\n"
msg_none: .asciz "tear: no event after 31 intervals, index "
msg_iv: .asciz "tear: min interval (ticks) "
msg_max: .asciz " max "
msg_sum: .asciz " sum of 30 "
msg_nl: .asciz "\n"
    .balign 4
# the panel's commands (copied from 04-screen-frame.S)
panel_table:
    .byte 3, 0xfd, 0x06, 0x08
    .byte 3, 0x61, 0x07, 0x04
    .byte 4, 0x62, 0x00, 0x04, 0x40
    .byte 4, 0x65, 0x08, 0x10, 0x21
    .byte 4, 0x66, 0x08, 0x10, 0x21
    .byte 3, 0x67, 0x21, 0x40
    .byte 5, 0x68, 0x9f, 0x30, 0x2a, 0x21
    .byte 4, 0xb1, 0x0f, 0x02, 0x04
    .byte 2, 0xb4, 0x01
    .byte 5, 0xb5, 0x02, 0x02, 0x0a, 0x14
    .byte 6, 0xb6, 0x44, 0x00, 0x9f, 0x00, 0x02
    .byte 3, 0xe6, 0x00, 0xff
    .byte 7, 0xe7, 0x01, 0x04, 0x03, 0x03, 0x00, 0x12
    .byte 4, 0xe8, 0x00, 0x50, 0x00
    .byte 2, 0xec, 0x52
    .byte 2, 0xdf, 0x11
    .byte 9, 0xe0, 0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16
    .byte 9, 0xe3, 0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05
    .byte 3, 0xe1, 0x2f, 0x76
    .byte 3, 0xe4, 0x75, 0x2f
    .byte 7, 0xe2, 0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f
    .byte 7, 0xe5, 0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26
    .byte 3, 0xf6, 0x01, 0x30
    .byte 4, 0xf1, 0x01, 0x01, 0x02
    .byte 3, 0xfd, 0xfa, 0xfc
    .byte 2, 0x3a, 0x55
    .byte 2, 0x35, 0x00
    .byte 2, 0x36, 0xa0
    .byte 0
