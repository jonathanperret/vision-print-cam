# Sensors over I2C, capture 320 x 240, show on the screen: sensors.md, i2c.md, capture.md.
    .include "macros.inc"
    .section .text
    .global _start
    .equ CY, 0x02150000
    .equ CC, 0x02162c00
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   dcache_on
    # supplies: selector 0 of 0x8868 (clocks-power.md), 525 ms
    l.mfspr r31, r0, 0x8868
    li      r30, ~0x1f
    l.and   r31, r31, r30
    l.ori   r31, r31, 0x10
    l.mtspr r0, r31, 0x8868
    bis     0x8868, 0x20
    l.addi  r3, r0, 525
    l.jal   delay_ms
    # pins: data and sync PD2-9,11,12,14 inputs; 5ffc in 0x810c
    bis     0x804c, 0x5bfc
    bis     0x810c, 0x5ffc
    # choose sensor 0 (front)
    bis     0x8868, 0x1000
    l.addi  r3, r0, 50
    l.jal   delay_ms
    l.addi  r3, r0, 12              # bank D
    l.addi  r4, r0, 2               # PD1
    l.addi  r5, r0, 0
    l.jal   pin_out
    l.addi  r3, r0, 50
    l.jal   delay_ms
    bis     0x800c, 2
    l.addi  r3, r0, 20
    l.jal   delay_ms
    bic     0x800c, 2
    l.addi  r3, r0, 50
    l.jal   delay_ms
    # clock 16 MHz on PD10
    bis     0x838c, 0x400
    bic     0x804c, 0x400
    bic     0x8850, 1 << 26
    bis     0x8850, 1 << 26
    l.mfspr r31, r0, 0x8348
    li      r30, ~0xc00
    l.and   r31, r31, r30
    l.ori   r31, r31, 2 << 10
    l.mtspr r0, r31, 0x8348
    bic     0x8848, 0x20
    l.addi  r3, r0, 17
    l.jal   sensor_clock
    l.jal   i2c_setup
    l.jal   i2c_stop
    l.addi  r3, r0, 20
    l.jal   delay_ms
    # ID
    l.addi  r3, r0, 0xfd
    l.addi  r4, r0, 0
    l.jal   sensor_write
    l.addi  r3, r0, 1
    l.jal   sensor_read
    l.ori   r4, r11, 0
    li      r3, s1
    l.jal   show
    l.addi  r3, r0, 1
    l.jal   delay_ms
    l.mfspr r31, r0, 0x8868
    li      r30, ~0x1f
    l.and   r31, r31, r30
    l.ori   r31, r31, 0x0e
    l.mtspr r0, r31, 0x8868
    l.addi  r3, r0, 1
    l.jal   delay_ms
    l.addi  r3, r0, 11              # 24 MHz
    l.jal   sensor_clock
    # the table
    li      r12, table
    l.addi  r13, r0, 0
1:  l.lbz   r3, 0(r12)
    l.lbz   r4, 1(r12)
    l.jal   sensor_write
    l.sfeqi r13, 0
    l.bnf   2f
    l.addi  r3, r0, 10
    l.jal   delay_ms
2:  l.addi  r12, r12, 2
    l.addi  r13, r13, 1
    l.sfltsi r13, 349
    l.bf    1b
    l.addi  r3, r0, 0xfd
    l.addi  r4, r0, 0
    l.jal   sensor_write
    l.addi  r3, r0, 0x31
    l.addi  r4, r0, 7
    l.jal   sensor_write
    print   s2
    # capture.md "Start"
    bic     0x8840, 1 << 27
    wr      0xb000, 0
    wr      0xb000, 0x286
    wr      0xb01c, 0x01df027f
    wr      0xb014, 0x8002f818
    wr      0xb030, 640 << 16
    wr      0xb034, 480 << 16
    bis     0xb004, 1 << 17
    wr      0xb180, (240 << 16) | 320
    wr      0xb184, (640 << 16) / 160
    wr      0xb188, (480 << 16) / 120
    li      r12, filt
    l.addi  r13, r0, 0
3:  l.lwz   r14, 0(r12)
    l.mtspr r13, r14, 0xb18c
    l.addi  r12, r12, 4
    l.addi  r13, r13, 4
    l.sfltsi r13, 96
    l.bf    3b
    wr      0xb068, 320
    bis     0xb004, 1 << 22
    bis     0xb008, 1 << 19
    bic     0xb018, 1 << 17
    bis     0xb018, 1 << 21
    li      r3, CY
    li      r4, 115200
    l.jal   ddrop
    wr      0xb060, CY
    wr      0xb064, CC
    l.jal   ticks
    l.ori   r14, r11, 0
4:  rd      r31, 0xb008
    li      r30, 1 << 19
    l.and   r31, r31, r30
    l.sfeqi r31, 0
    l.bf    5f
    l.jal   ticks
    l.sub   r31, r11, r14
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 2000
    l.bf    4b
    print   s3
5:  wr      0xb00c, 0x5a
    bis     0xb014, 0x8008005a
    bis     0xb018, 1 << 18
    bis     0xb014, 1 << 31
    bis     0xb000, 1
    l.jal   screen_init
    l.addi  r16, r0, 4               # pictures
loop:
    l.jal   ticks
    l.ori   r14, r11, 0
6:  rd      r31, 0xb00c
    l.andi  r31, r31, 2
    l.sfnei r31, 0
    l.bf    7f
    l.jal   ticks
    l.sub   r31, r11, r14
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 15000
    l.bf    6b
    print   s4
    rd      r4, 0xb00c
    li      r3, s5
    l.jal   show
7:  rd      r31, 0xb00c
    wrr     r31, 0xb00c
    li      r3, CY
    li      r4, 115200
    l.jal   ddrop
    print   s6
    l.addi  r16, r16, -1
    l.sfnei r16, 0
    l.bf    8f
    # stop (capture.md "Traps"), show
    bic     0xb014, 1 << 31
    bic     0xb000, 1
    li      r3, CY
    li      r4, CC
    li      r5, 0x52081
    l.jal   screen_frame
    l.jal   backlight_on
    print   done
9:  l.j     9b
8:  wr      0xb060, CY
    wr      0xb064, CC
    bis     0xb018, 1 << 18
    l.j     loop

sensor_clock:                        # r3 = 0x884c 12:8
    l.mfspr r31, r0, 0x884c
    li      r30, ~0x1f00
    l.and   r31, r31, r30
    l.slli  r30, r3, 8
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x884c
    ret
i2c_setup:
    bis     0x838c, 0xa000
    bis     0x810c, 0xa000
    bis     0x800c, 0xa000
    bic     0x804c, 0x2000
    bis     0x804c, 0x8000
    bis     0x808c, 0xa000
    bic     0x80cc, 0xa000
    l.mfspr r31, r0, 0x8348
    li      r30, ~7
    l.and   r31, r31, r30
    l.ori   r31, r31, 3
    l.mtspr r0, r31, 0x8348
    wr      0x9090, 143
    bis     0x9094, 0x80
    ret
i2c_wait:                           # status bit 0, 3 ms
    l.mfspr r27, r0, 0x9804
1:  rd      r31, 0x90a4
    l.andi  r31, r31, 1
    l.sfnei r31, 0
    l.bf    2f
    l.mfspr r31, r0, 0x9804
    l.sub   r31, r31, r27
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 100
    l.bf    1b
    push
    print   i2cto
    pop
2:  ret
i2c_cmd:                            # r3 = command bits
    push
    wrr     r3, 0x90a0
    l.jal   i2c_wait
    wr      0x90a0, 1
    pop
    ret
i2c_start:                          # no wait: the write recipe of i2c.md has none after 80
    wr      0x90a0, 0x80
    ret
i2c_stop:   l.addi r3, r0, 0x40
    l.j     i2c_cmd
i2c_send:                           # r3 = byte; prints if not acknowledged
    wrr     r3, 0x909c
    l.addi  r3, r0, 0x10
    push
    wrr     r3, 0x90a0
    l.jal   i2c_wait
    wr      0x90a0, 1
    rd      r31, 0x90a4
    l.andi  r31, r31, 0x80
    l.sfeqi r31, 0
    l.bf    1f
    print   nack
1:  pop
    ret
sensor_write:                       # r3 = reg, r4 = value
    push
    l.ori   r24, r3, 0
    l.ori   r25, r4, 0
    l.jal   i2c_start
    l.addi  r3, r0, 0x42
    l.jal   i2c_send
    l.ori   r3, r24, 0
    l.jal   i2c_send
    l.ori   r3, r25, 0
    l.jal   i2c_send
    l.jal   i2c_stop
    pop
    ret
sensor_read:                        # r3 = reg, r11 = value
    push
    l.ori   r24, r3, 0
    l.jal   i2c_start
    l.addi  r3, r0, 0x42
    l.jal   i2c_send
    l.ori   r3, r24, 0
    l.jal   i2c_send
    l.jal   i2c_stop
    l.jal   i2c_start
    l.addi  r3, r0, 0x43
    l.jal   i2c_send
    l.addi  r3, r0, 0x28
    l.jal   i2c_cmd
    rd      r11, 0x9098
    l.andi  r11, r11, 0xff
    l.addi  r1, r1, -4
    l.sw    0(r1), r11
    l.jal   i2c_stop
    l.lwz   r11, 0(r1)
    l.addi  r1, r1, 4
    pop
    ret

    .section .words, "a"
filt:
    .word 0x2113fefe,0x01fefe13,0x2010fdff,0x01fdff17,0x220cfcff,0x01fc001a,0x1f09fc00,0x00fc031d
    .word 0x2006fc00,0x00fc061c,0x1d03fc00,0x00fc091f,0x1a00fc01,0xfffc0c22,0x17fffd01,0xfffd1020
    .word 0xfe112011,0xff141f0e,0x00171f0a,0x02191e07,0x051b1b05,0x071e1902,0x0a1f1700,0x0e1f14ff
    .section .bytes, "a"
table:
    .include "sensor_table.inc"
    str     s1, "sensor ID "
    str     s2, "table written\n"
    str     s3, "bit 19 of b008 did not clear\n"
    str     s4, "no picture\n"
    str     s5, "b00c "
    str     s6, "picture\n"
    str     i2cto, "i2c timeout\n"
    str     nack, "nack\n"
    str     done, "camera: done\n"
