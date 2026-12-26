# Printer, black and white, 128 lines: printer.md "A job", "A line", "Heat". EMULATOR ONLY until checked.
# Picture: a block at dot 383 side (left) in the first 40 lines, a bar across, a block at dot 0 side later.
    .include "macros.inc"
    .section .text
    .global _start
    .equ LINE, 0x02100000            # 384 bytes, 0 black 255 white
_start:
    li      r1, 0x023ffff0
    l.jal   init                     # PA9 low first
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.addi  r3, r0, 4                # PB6 low, PB5 high
    l.addi  r4, r0, 0x40
    l.addi  r5, r0, 0
    l.jal   pin_out
    l.addi  r3, r0, 4
    l.addi  r4, r0, 0x20
    l.addi  r5, r0, 0x20
    l.jal   pin_out
    l.addi  r3, r0, 12               # PD0
    l.addi  r4, r0, 1
    l.addi  r5, r0, 0
    l.jal   pin_out
    l.addi  r3, r0, 16               # PE10, PE11
    l.addi  r4, r0, 0xc00
    l.addi  r5, r0, 0
    l.jal   pin_out
    l.addi  r3, r0, 0                # PA3
    l.addi  r4, r0, 8
    l.addi  r5, r0, 0
    l.jal   pin_out
    wr      0x9904, 0xffffffff       # free counter for the pulses
    wr      0x9900, 0x42
    # 1: I2C off
    bic     0x8348, 7
    bic     0x9094, 0x80
    # 2: PA7 input without pulls, PA6 input pull-up
    bic     0x8340, 0x3e0
    bic     0x8100, 0x80
    bis     0x8040, 0xc0
    bic     0x8080, 0x80
    bis     0x8080, 0x40
    bic     0x80c0, 0xc0
    bis     0x8380, 0xc0
    # 3, 4
    bic     0x0018, 0x6
    bis     0x8004, 0x40             # PB6 high
    l.addi  r3, r0, 138
    l.jal   delay_us2                # >= 83 us
    l.addi  r3, r0, 12
    l.addi  r4, r0, 0x8000
    l.addi  r5, r0, 0
    l.jal   pin_out
    l.addi  r3, r0, 12
    l.addi  r4, r0, 0x2000
    l.addi  r5, r0, 0
    l.jal   pin_out
    l.addi  r3, r0, 1400
    l.jal   delay_us2
    # 5: paper, thermistor
    rd      r31, 0x8000
    l.andi  r31, r31, 0x80
    l.sfnei r31, 0
    l.bf    nopaper
    bic     0x8840, 0x20000000
    l.addi  r3, r0, 0x11
    wrr     r3, 0x9170
    wr      0x9174, 71
    l.addi  r3, r0, 60
    l.jal   delay_us2
    wr      0x9170, 0x91
    l.addi  r3, r0, 30
    l.jal   delay_us2
    rd      r18, 0x9178
    l.andi  r18, r18, 0x3ff
    l.ori   r4, r18, 0
    li      r3, sth
    l.jal   show
    l.sflesi r18, 404
    l.bf    hot
    # base for black and white
    li      r20, heat
1:  l.lwz   r21, 0(r20)              # threshold
    l.sfgts r18, r21
    l.bf    2f
    l.addi  r20, r20, 8
    l.j     1b
2:  l.lwz   r19, 4(r20)              # units
    l.ori   r4, r19, 0
    li      r3, sunits
    l.jal   show
    l.addi  r3, r0, 1680
    l.jal   delay_us2                # 6: 840 us
    l.addi  r14, r0, 0               # line
    l.addi  r15, r0, 0               # motor phase 0..7
line:
    # pattern for this line
    li      r20, LINE
    l.addi  r21, r0, 0
3:  l.addi  r22, r0, 255
    l.sflts r14, r0
    l.sfltsi r14, 40                 # lines 0-39: block at dots 320..383
    l.bnf   4f
    l.sfgesi r21, 320
    l.bf    black
4:  l.sfgesi r14, 56
    l.bnf   5f
    l.sfltsi r14, 72
    l.bf    black
5:  l.sfgesi r14, 88
    l.bnf   store
    l.sfltsi r21, 96                 # lines 88-127: block at dots 0..95
    l.bnf   store
black:
    l.addi  r22, r0, 0
store:
    l.add   r23, r20, r21
    l.sb    0(r23), r22
    l.addi  r21, r21, 1
    l.sfltsi r21, 384
    l.bf    3b
    l.addi  r16, r0, 0               # half: 0 even dots, 1 odd
half:
    l.addi  r17, r0, 0               # pass
pass:
    l.andi  r31, r17, 15
    l.sfnei r31, 0
    l.bf    6f
    l.jal   step
    l.addi  r3, r0, 1680
    l.jal   delay_us2
6:  # shift 384 bits, dot 383 first
    l.addi  r21, r0, 383
7:  li      r20, LINE
    l.add   r20, r20, r21
    l.lbz   r22, 0(r20)
    l.andi  r23, r21, 1
    l.sfeq  r23, r16
    l.bnf   8f
    l.sfleui r22, 128                # black and white: at most 128
    l.bnf   8f
    bis     0x800c, 0x8000
    l.j     9f
8:  bic     0x800c, 0x8000
9:  bis     0x800c, 0x2000
    bic     0x800c, 0x2000
    l.addi  r21, r21, -1
    l.sfgesi r21, 0
    l.bf    7b
    bic     0x8004, 0x20             # latch
    bis     0x8004, 0x20
    # strobe: r19 units of 1.667 us = 240 counts, limit 120 units
    l.muli  r20, r19, 240
    l.sfleui r20, 120 * 240
    l.bf    10f
    li      r20, 120 * 240
10: rd      r21, 0x9908
    bis     0x8000, 0x200
11: rd      r22, 0x9908
    l.sub   r22, r22, r21
    l.sfltu r22, r20
    l.bf    11b
    bic     0x8000, 0x200
    l.addi  r17, r17, 1
    l.sfltsi r17, 32
    l.bf    pass
    wr      0x880c, 0x50005
    rd      r31, 0x8000
    l.andi  r31, r31, 0x80
    l.sfnei r31, 0
    l.bf    nopaper
    l.addi  r16, r16, 1
    l.sfltsi r16, 2
    l.bf    half
    l.addi  r14, r14, 1
    l.sfltsi r14, 128
    l.bf    line
    # 8: feed 80 lines
    l.addi  r14, r0, 0
12: l.addi  r16, r0, 4
13: l.jal   step
    l.addi  r3, r0, 4200
    l.jal   delay_us2
    l.addi  r16, r16, -1
    l.sfnei r16, 0
    l.bf    13b
    l.addi  r3, r0, 10000
    l.jal   delay_us2
    wr      0x880c, 0x50005
    l.addi  r14, r14, 1
    l.sfltsi r14, 80
    l.bf    12b
    print   done
    l.j     off
nopaper: print snp
    l.j     off
hot:     print shot
off:                                 # 9: PA9 low, phases 0, PB6 low
    bic     0x8000, 0x200
    bic     0x800c, 1
    bic     0x8010, 0xc00
    bic     0x8000, 8
    bic     0x8004, 0x40
    print   soff
14: wr      0x880c, 0x5500
15: l.j     15b

step:                                # next half-step: order PD0, PE10, PA3, PE11 (bit 3..0)
    l.addi  r15, r15, 1
    l.andi  r15, r15, 7
    li      r31, phases
    l.add   r31, r31, r15
    l.lbz   r28, 0(r31)
    l.andi  r29, r28, 8
    l.sfnei r29, 0
    bic     0x800c, 1
    l.andi  r29, r28, 8
    l.sfeqi r29, 0
    l.bf    1f
    bis     0x800c, 1
1:  bic     0x8010, 0xc00
    l.andi  r29, r28, 4
    l.sfeqi r29, 0
    l.bf    2f
    bis     0x8010, 0x400
2:  bic     0x8000, 8
    l.andi  r29, r28, 2
    l.sfeqi r29, 0
    l.bf    3f
    bis     0x8000, 8
3:  l.andi  r29, r28, 1
    l.sfeqi r29, 0
    l.bf    4f
    bis     0x8010, 0x800
4:  ret
delay_us2:                           # r3 half-microseconds (72 counts each)
    l.muli  r31, r3, 72
    l.mfspr r30, r0, 0x9908
1:  l.mfspr r29, r0, 0x9908
    l.sub   r29, r29, r30
    l.sfltu r29, r31
    l.bf    1b
    ret

    .section .words, "a"
heat:   .word 749,60, 699,54, 649,48, 599,42, 549,36, 499,30, 449,24, 404,24
    .section .bytes, "a"
phases: .byte 0xa,0x2,0x6,0x4,0x5,0x1,0x9,0x8
    str     sth, "thermistor "
    str     sunits, "pulse units "
    str     done, "printed\n"
    str     snp, "no paper\n"
    str     shot, "head too hot\n"
    str     soff, "head supply off\n"
