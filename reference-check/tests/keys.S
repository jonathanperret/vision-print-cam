# Keys on ADC channel 3: adc.md "One reading", keys.md values, "within 29 for 20 ms". Also the battery.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    bic     0x8840, 0x20000000      # ADC gate
    print   m0
    l.addi  r10, r0, -1             # key last announced
    l.addi  r13, r0, -1             # candidate
    l.addi  r14, r0, 0              # time it has held, ms
loop:
    l.addi  r3, r0, 3
    l.jal   adc
    l.ori   r12, r11, 0
    l.jal   name_of                 # r11 = index 0..7 or 8 none-matching
    l.sfne  r11, r13
    l.bnf   1f
    l.ori   r13, r11, 0
    l.addi  r14, r0, 0
1:  l.addi  r14, r14, 5
    l.sflts r14, r0
    l.sfltsi r14, 20
    l.bf    2f
    l.sfeq  r13, r10
    l.bf    2f
    l.ori   r10, r13, 0
    l.muli  r3, r13, 8
    li      r4, names
    l.add   r3, r3, r4
    l.jal   puts
    li      r3, s1
    l.ori   r4, r12, 0
    l.jal   show
2:  l.addi  r3, r0, 5
    l.jal   delay_ms
    l.j     loop

name_of:                            # r12 = reading
    li      r20, table
    l.addi  r11, r0, 0
1:  l.lwz   r21, 0(r20)
    l.sub   r22, r12, r21
    l.sfges r22, r0
    l.bf    2f
    l.sub   r22, r0, r22
2:  l.sflesi r22, 29
    l.bnf   3f
    ret
3:  l.addi  r20, r20, 4
    l.addi  r11, r11, 1
    l.sfltsi r11, 8
    l.bf    1b
    ret                             # 8: none of them

adc:                                # r3 = channel, r11 = result
    l.ori   r20, r3, 0x10
    wrr     r20, 0x9170
    wr      0x9174, 71
    l.addi  r21, r0, 100
1:  l.addi  r21, r21, -1
    l.sfnei r21, 0
    l.bf    1b
    l.ori   r20, r20, 0x80
    wrr     r20, 0x9170
    l.addi  r21, r0, 20
2:  l.addi  r21, r21, -1
    l.sfnei r21, 0
    l.bf    2b
3:  rd      r31, 0x9170
    l.andi  r31, r31, 0x40
    l.sfnei r31, 0
    l.bf    3b
    rd      r11, 0x9178
    l.andi  r11, r11, 0x3ff
    ret

    .section .words, "a"
table:  .word 1023, 921, 791, 712, 514, 255, 132, 15
    .section .bytes, "a"
names:
    .asciz "none   "
    .asciz "DOWN   "
    .asciz "PRINT  "
    .asciz "M      "
    .asciz "BACK   "
    .asciz "SHUTTER"
    .asciz "UP     "
    .asciz "POWER  "
    .asciz "?      "
    str     m0, "keys: press them\n"
    str     s1, " adc "
