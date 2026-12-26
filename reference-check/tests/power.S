# Lamp, LED, battery, clock, alarm, chip memory, power off: camera/power.md, gpio.md, adc.md.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   pm_on
    # registers as found
    .irp reg, 0x40, 0x42, 0x44, 0x54, 0x58, 0x5a
    l.addi  r3, r0, \reg
    l.jal   pm_read
    l.ori   r4, r11, \reg << 8
    li      r3, s0
    l.jal   show
    .endr
    # clock: read, set, read
    l.jal   clock_read
    l.ori   r4, r12, 0
    li      r3, s1
    l.jal   show
    li      r12, 0x31000000
    l.jal   clock_write
    l.jal   clock_read
    l.ori   r4, r12, 0
    li      r3, s2
    l.jal   show
    l.addi  r3, r0, 2100
    l.jal   delay_ms
    l.jal   clock_read
    l.ori   r4, r12, 0
    li      r3, s3
    l.jal   show
    # alarm 2 s from now: time with 51, armed by 21 in register 58
    l.addi  r12, r12, 2
    bis     0x88e0, 0x140
    l.addi  r3, r0, 0x51
    l.jal   pm_byte_
    .irp sh, 24, 16, 8, 0
    l.srli  r3, r12, \sh
    l.andi  r3, r3, 0xff
    l.jal   pm_byte_
    .endr
    bic     0x88e0, 0x100
    l.addi  r3, r0, 0x58
    l.jal   pm_read
    l.ori   r4, r11, 0x21
    l.addi  r3, r0, 0x58
    l.jal   pm_write
    rd      r4, 0x88e0
    li      r3, s4
    l.jal   show
    l.addi  r3, r0, 2500
    l.jal   delay_ms
    rd      r4, 0x88e0
    li      r3, s5
    l.jal   show
    wr      0x88e4, 7
    rd      r4, 0x88e0
    li      r3, s6
    l.jal   show
    # chip memory: 53 address bytes; 52 address bytes
    bis     0x88e0, 0x140
    l.addi  r3, r0, 0x53
    l.jal   pm_byte_
    l.addi  r3, r0, 16
    l.jal   pm_byte_
    l.addi  r3, r0, 0x5a
    l.jal   pm_byte_
    bic     0x88e0, 0x100
    bis     0x88e0, 0x140
    l.addi  r3, r0, 0x52
    l.jal   pm_byte_
    l.addi  r3, r0, 16
    l.jal   pm_byte_
    l.addi  r3, r0, 0
    l.jal   pm_byte_
    l.ori   r10, r11, 0
    bic     0x88e0, 0x100
    l.ori   r4, r10, 0
    li      r3, s7
    l.jal   show
    # battery: power.md "Battery"
    l.addi  r3, r0, 0x54
    l.jal   pm_read
    l.ori   r4, r11, 0x20
    l.addi  r3, r0, 0x54
    l.jal   pm_write
    bis     0x8868, 0x8000
    l.addi  r3, r0, 40
    l.jal   delay_ms
    bic     0x8840, 0x20000000
    l.addi  r3, r0, 9
    l.jal   adc16
    l.ori   r12, r11, 0
    l.addi  r3, r0, 11
    l.jal   adc16
    l.ori   r13, r11, 0
    l.lwz   r14, 0x4fa8(r0)         # power.md: factory word left by the ROM
    l.andi  r14, r14, 0x7f
    l.addi  r14, r14, 737
    l.sfeqi r14, 737
    l.bnf   1f
    l.addi  r14, r0, 800
1:  l.ori   r4, r12, 0
    li      r3, s8
    l.jal   show
    l.ori   r4, r13, 0
    li      r3, s9
    l.jal   show
    l.ori   r4, r14, 0
    li      r3, s10
    l.jal   show
    l.mul   r4, r12, r14
    l.divu  r4, r4, r13
    l.slli  r4, r4, 1
    l.addi  r4, r4, 20
    li      r3, s11
    l.jal   show
    # lamp PB0 and status LED PA7
    l.addi  r3, r0, 4               # bank B
    l.addi  r4, r0, 1
    l.addi  r5, r0, 1
    l.jal   pin_out
    l.addi  r3, r0, 0               # bank A: PA7, taken back from the UART
    l.addi  r4, r0, 0x80
    l.addi  r5, r0, 0x80
    l.jal   pin_out
    rd      r4, 0x8004
    li      r3, s12                 # UART pin given away, emulator still shows text
    l.jal   show
    l.addi  r3, r0, 200
    l.jal   delay_ms
    bic     0x8004, 1
    # turn off: power.md "Turning off"
    print   m1
1:  l.addi  r3, r0, 3
    l.jal   adc16
    l.sfltsi r11, 40
    l.bf    1b
    wr      0x880c, 0x5500
    l.addi  r3, r0, 0x54
    l.jal   pm_read
    li      r12, ~0x60              # backlight (6), then bit 5
    l.and   r4, r11, r12
    l.addi  r3, r0, 0x54
    l.jal   pm_write
    l.addi  r3, r0, 0x44
    l.addi  r4, r0, 0x10
    l.jal   pm_write
    l.addi  r3, r0, 0x42
    l.addi  r4, r0, 0xe0
    l.jal   pm_write
    l.addi  r3, r0, 0x40
    l.addi  r4, r0, 0x02
    l.jal   pm_write
2:  l.j     2b

pm_byte_:                            # as lib's, repeated to use inside a command
    wrr     r3, 0x88ec
1:  rd      r31, 0x88e0
    l.andi  r31, r31, 8
    l.sfnei r31, 0
    l.bf    1b
    rd      r11, 0x88ec
    ret
clock_read:                          # r12 = seconds
    push
    bis     0x88e0, 0x140
    l.addi  r3, r0, 0xe0
    l.jal   pm_byte_
    l.addi  r12, r0, 0
    .irp i, 0, 1, 2, 3
    l.addi  r3, r0, 0
    l.jal   pm_byte_
    l.slli  r12, r12, 8
    l.or    r12, r12, r11
    .endr
    bic     0x88e0, 0x100
    pop
    ret
clock_write:
    push
    bis     0x88e0, 0x140
    l.addi  r3, r0, 0xf0
    l.jal   pm_byte_
    .irp sh, 24, 16, 8, 0
    l.srli  r3, r12, \sh
    l.andi  r3, r3, 0xff
    l.jal   pm_byte_
    .endr
    bic     0x88e0, 0x100
    pop
    ret
adc16:                               # r3 = channel, r11 = mean of 16
    push
    l.ori   r25, r3, 0x10
    wrr     r25, 0x9170
    wr      0x9174, 71
    l.addi  r3, r0, 1
    l.jal   delay_ms                # delay_ms uses r20-r23
    l.ori   r20, r25, 0
    l.addi  r23, r0, 16
    l.addi  r24, r0, 0
1:  l.ori   r21, r20, 0x80
    wrr     r20, 0x9170
    wrr     r21, 0x9170
    l.addi  r22, r0, 20
2:  l.addi  r22, r22, -1
    l.sfnei r22, 0
    l.bf    2b
3:  rd      r31, 0x9170
    l.andi  r31, r31, 0x40
    l.sfnei r31, 0
    l.bf    3b
    rd      r31, 0x9178
    l.andi  r31, r31, 0x3ff
    l.add   r24, r24, r31
    l.addi  r23, r23, -1
    l.sfnei r23, 0
    l.bf    1b
    l.srli  r11, r24, 4
    pop
    ret

    str     s0, "power reg<<8|value "
    str     s1, "clock as found "
    str     s2, "clock after set 31000000 "
    str     s3, "clock 2.1 s later "
    str     s4, "88e0 after arming "
    str     s5, "88e0 2.5 s later (bit 1 = alarm) "
    str     s6, "88e0 after 88e4=7 "
    str     s7, "chip memory 16 reads "
    str     s8, "adc9 "
    str     s9, "adc11 "
    str     s10, "reference "
    str     s11, "millivolts "
    str     s12, "bank B level with lamp on "
    str     m1, "turning off\n"
