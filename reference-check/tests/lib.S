# Common routines, each written from docs/hardware alone.
    .include "macros.inc"
    .section .text
    .global init, uart_init, putc, puts, puthex, nl, show, delay_ms, timer0_start, clock144
    .global pm_on, pm_read, pm_write, pin_out, ticks

# init: overview.md "What a program needs" 1-4 (stack is set by the caller)
init:
    push
    bic     0x0018, 0x6                 # interrupts off
    l.ori   r3, r0, 0x2000              # cpu.md: instruction cache off, emptied, on
    l.mfspr r4, r3, 0
    l.andi  r5, r4, 0xfffe
    l.mtspr r3, r5, 0
    l.mtspr r0, r0, 0x2008
    l.ori   r4, r4, 1
    l.mtspr r3, r4, 0
    wr      0x880c, 0x5500              # watchdog stopped
    l.jal   pa9_low
    pop
    ret

pa9_low:                                # gpio.md "A pin of the program's", PA9 low
    bis     0x8380, 0x200
    bic     0x8100, 0x200
    bic     0x8140, 0x200
    bic     0x8000, 0x200
    bic     0x8040, 0x200
    bic     0x81c0, 0x200
    bic     0x8200, 0x200
    bic     0x8080, 0x200
    bic     0x80c0, 0x200
    ret

timer0_start:                           # timers.md "Timer 0, the time"
    bic     0x8840, 0x400
    bis     0x8848, 0x01000000
    wr      0x9800, 0x721
    wr      0x9808, 0x3fff
    ret

# clock144: clocks-power.md "PLL1": USB detached, timer 0 running, the writes in one cache line
clock144:
    push
    l.jal   timer0_start
    bic     0xa004, 0x40                # USB: POWER bit 6
    li      r5, 0x112a8800
    l.addi  r6, r0, 0x1123
    l.j     1f
    .balignl 32, 0x15000000
1:  l.mtspr r0, r5, 0x885c
    l.mtspr r0, r6, 0x8858
    l.addi  r4, r0, 500
2:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    2b
    l.nop
    pop
    ret

uart_init:                              # uart.md "To set it up"
    l.mfspr r31, r0, 0x8340
    li      r30, ~0x3ff
    l.and   r31, r31, r30
    l.ori   r31, r31, 6 << 5
    l.mtspr r0, r31, 0x8340
    bis     0x8100, 0x80
    bic     0x8040, 0x80
    wr      0x9084, 1249
    bis     0x908c, 0x30
    bis     0x9080, 0x10
    ret

putc:                                   # r3 = byte
    l.mtspr r0, r3, 0x9088
1:  l.mfspr r31, r0, 0x908c
    l.andi  r31, r31, 2
    l.sfeqi r31, 0
    l.bf    1b
    l.addi  r31, r0, 1
    l.mtspr r0, r31, 0x908c
    ret

puts:                                   # r3 = string
    push
    l.ori   r20, r3, 0
1:  l.lbz   r3, 0(r20)
    l.sfeqi r3, 0
    l.bf    2f
    l.jal   putc
    l.addi  r20, r20, 1
    l.j     1b
2:  pop
    ret

nl: push
    l.addi  r3, r0, 10
    l.jal   putc
    pop
    ret

puthex:                                 # r3 = word, eight digits and a space
    push
    l.ori   r21, r3, 0
    l.addi  r22, r0, 28
1:  l.srl   r3, r21, r22
    l.andi  r3, r3, 15
    l.sfltsi r3, 10
    l.bf    2f
    l.addi  r3, r3, 'a' - '0' - 10
2:  l.addi  r3, r3, '0'
    l.jal   putc
    l.addi  r22, r22, -4
    l.sfgesi r22, 0
    l.bf    1b
    l.addi  r3, r0, ' '
    l.jal   putc
    pop
    ret

show:                                   # r3 = label, r4 = value: "label value\n"
    push
    l.addi  r1, r1, -4
    l.sw    0(r1), r4
    l.jal   puts
    l.lwz   r3, 0(r1)
    l.addi  r1, r1, 4
    l.jal   puthex
    l.jal   nl
    pop
    ret

ticks:                                  # r11 = timer 0 count, 14 bits
    l.mfspr r11, r0, 0x9804
    l.andi  r11, r11, 0x3fff
    ret

delay_ms:                               # r3 = milliseconds, by timer 0 (33 steps each)
    l.muli  r20, r3, 33
    l.mfspr r21, r0, 0x9804
1:  l.mfspr r22, r0, 0x9804
    l.sub   r23, r22, r21
    l.andi  r23, r23, 0x3fff
    l.ori   r21, r22, 0
    l.sub   r20, r20, r23
    l.sfgtsi r20, 0
    l.bf    1b
    ret

# power.md "The bus"
pm_on:
    bic     0x8840, 0x20000
    bis     0x88e0, 0x40
    ret
pm_byte:                                # r3 = byte to send, r11 = answer
    l.mtspr r0, r3, 0x88ec
1:  l.mfspr r31, r0, 0x88e0
    l.andi  r31, r31, 8
    l.sfnei r31, 0
    l.bf    1b
    l.mfspr r11, r0, 0x88ec
    ret
pm_read:                                # r3 = register, r11 = value
    push
    bis     0x88e0, 0x140
    l.jal   pm_byte
    l.addi  r3, r0, 0
    l.jal   pm_byte
    bic     0x88e0, 0x100
    pop
    ret
pm_write:                               # r3 = register, r4 = value
    push
    bis     0x88e0, 0x140
    l.addi  r3, r3, 1
    l.jal   pm_byte
    l.ori   r3, r4, 0
    l.jal   pm_byte
    bic     0x88e0, 0x100
    pop
    ret

pin_out:                                # r3 = bank offset (0,4,..), r4 = mask, r5 = level mask; gpio.md order
    l.mfspr r31, r3, 0x8380
    l.or    r31, r31, r4
    l.mtspr r3, r31, 0x8380
    l.xori  r30, r4, -1
    l.mfspr r31, r3, 0x8100
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x8100
    l.mfspr r31, r3, 0x8140
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x8140
    l.mfspr r31, r3, 0x8000
    l.and   r31, r31, r30
    l.or    r31, r31, r5
    l.mtspr r3, r31, 0x8000
    l.mfspr r31, r3, 0x8040
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x8040
    l.mfspr r31, r3, 0x81c0
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x81c0
    l.mfspr r31, r3, 0x8200
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x8200
    l.mfspr r31, r3, 0x8080
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x8080
    l.mfspr r31, r3, 0x80c0
    l.and   r31, r31, r30
    l.mtspr r3, r31, 0x80c0
    ret

# ---- screen: display.md "Set-up" and "From picture to panel", camera/screen.md ----
    .section .text
    .global screen_init, screen_cmd, screen_data, screen_frame, backlight_on, dcache_on, dflush, ddrop
    .global pe2, lcd_byte, screen_reg_frame

dcache_on:                              # registers.md 1808, 1800
    li      r31, 0x02000000
    l.mtspr r0, r31, 0x1808
    l.ori   r30, r0, 0x1800
    l.mfspr r31, r30, 0
    l.ori   r31, r31, 1
    l.mtspr r30, r31, 0
    ret
# dflush(r3 addr, r4 bytes): write back; ddrop: write back and drop. At most 256 lines a time.
dflush: l.ori r27, r0, 0x180c
    l.j     1f
ddrop:  l.ori r27, r0, 0x1814
1:  l.sfgtsi r4, 0
    l.bnf   3f
    l.ori   r28, r4, 0
    l.sfleui r28, 4096
    l.bf    2f
    l.ori   r28, r0, 4096
2:  l.addi  r31, r28, 15
    l.srli  r31, r31, 4
    l.addi  r31, r31, -1
    l.mtspr r0, r31, 0x181c
    l.mtspr r27, r3, 0
    l.add   r3, r3, r28
    l.sub   r4, r4, r28
    l.j     1b
3:  ret

pe2:                                    # r3 = 0 command, 1 data; then about 200 l.nop
    l.mfspr r31, r0, 0x8010
    l.ori   r31, r31, 4
    l.sfnei r3, 0
    l.bf    1f
    l.xori  r31, r31, 4
1:  l.mtspr r0, r31, 0x8010
    l.addi  r31, r0, 200
2:  l.addi  r31, r31, -1
    l.sfnei r31, 0
    l.bf    2b
    ret

lcd_byte:                               # r3 = byte
    l.mtspr r0, r3, 0xa858
1:  l.mfspr r31, r0, 0xa804
    l.sfltsi r31, 0
    l.bnf   1b
    ret

screen_cmd:                             # r3 = command
    push
    l.ori   r24, r3, 0
    l.addi  r3, r0, 0
    l.jal   pe2
    l.ori   r3, r24, 0
    l.jal   lcd_byte
    l.addi  r3, r0, 1
    l.jal   pe2
    pop
    ret

screen_init:
    push
    bic     0x8840, 0x02000080          # 1: gates 25 and 7
    l.mfspr r31, r0, 0x8348             # 2: selector 16 = 13
    li      r30, ~0x3c0
    l.and   r31, r31, r30
    l.ori   r31, r31, 13 << 6
    l.mtspr r0, r31, 0x8348
    bis     0x8388, 0x1fe0
    bic     0x8048, 0x1fe0
    bis     0x8108, 0x1fe0
    bis     0x8390, 0x1e
    bic     0x8050, 0x16
    bis     0x8050, 0x8
    bis     0x8110, 0x1e
    wr      0xa804, 0x00809f00          # 3
    wr      0xa808, 6
    wr      0xa80c, 0x44
    wr      0xa810, 0x090000ff
    wr      0x887c, 0x28
    .irp reg, 0xa814, 0xa818, 0xa81c, 0xa820, 0xa824, 0xa828, 0xa82c, 0xa830, 0xa834, 0xa838, 0xa860, 0xa864
    wr      \reg, 0                     # 4
    .endr
    wr      0xc804, 0xf                 # 5
    wr      0xc808, 0
    wr      0xc80c, 0
    wr      0xc814, 0
    wr      0xc81c, 0x707
    wr      0xc824, 0
    wr      0xc838, 0x4000
    .irp reg, 0xc83c, 0xc840, 0xc844, 0xc848, 0xc84c, 0xc850, 0xc854, 0xc858, 0xc85c, 0xc860, 0xc864, 0xc868, 0xc86c, 0xc870, 0xc874, 0xc878
    wr      \reg, 0
    .endr
    li      r20, filter                 # 6: 40 words
    l.addi  r21, r0, 0
1:  l.lwz   r22, 0(r20)
    l.mtspr r21, r22, 0xc880
    l.addi  r20, r20, 4
    l.addi  r21, r21, 4
    l.sfltsi r21, 160
    l.bf    1b
    wr      0xa800, 0x11                # 7
    # 8: reset line (camera/screen.md): high 50, low 100, high 50 ms
    l.jal   lcd_high
    l.addi  r3, r0, 50
    l.jal   delay_ms
    bic     0x886c, 0x400
    bis     0x8874, 0x100
    l.addi  r3, r0, 100
    l.jal   delay_ms
    l.jal   lcd_high
    l.addi  r3, r0, 50
    l.jal   delay_ms
    li      r25, panel                  # commands: count, command, data...
2:  l.lbz   r26, 0(r25)
    l.sfeqi r26, 0xff
    l.bf    4f
    l.lbz   r3, 1(r25)
    l.addi  r25, r25, 2
    l.jal   screen_cmd
3:  l.sfeqi r26, 0
    l.bf    5f
    l.lbz   r3, 0(r25)
    l.jal   lcd_byte
    l.addi  r25, r25, 1
    l.addi  r26, r26, -1
    l.j     3b
5:  l.lbz   r27, -1(r25)                # the command just sent (when it had no data)
    l.sfeqi r27, 0x11
    l.bnf   6f
    l.addi  r3, r0, 200
    l.jal   delay_ms
6:  l.sfeqi r27, 0x29
    l.bnf   2b
    l.addi  r3, r0, 10
    l.jal   delay_ms
    l.j     2b
4:  pop
    ret

lcd_high:
    bis     0x886c, 0x3
    bic     0x8874, 0x100
    l.mfspr r31, r0, 0x886c
    li      r30, ~0x38000400
    l.and   r31, r31, r30
    li      r30, 0x10000400
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x886c
    ret

backlight_on:                           # bit 6 of power chip register 54
    push
    l.jal   pm_on
    l.addi  r3, r0, 0x54
    l.jal   pm_read
    l.ori   r4, r11, 0x40
    l.addi  r3, r0, 0x54
    l.jal   pm_write
    pop
    ret

# screen_frame(r3 = luma, r4 = chroma, r5 = c818): 320 x 240, order 0, MADCTL a0, waits for the end
screen_frame:
    push
    l.addi  r1, r1, -12
    l.sw    0(r1), r5
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    l.addi  r3, r0, 0x2a
    l.jal   screen_cmd
    .irp b, 0, 0, 1, 0x3f
    l.addi  r3, r0, \b
    l.jal   lcd_byte
    .endr
    l.addi  r3, r0, 0x2b
    l.jal   screen_cmd
    .irp b, 0, 0, 0, 0xef
    l.addi  r3, r0, \b
    l.jal   lcd_byte
    .endr
    l.addi  r3, r0, 0x2c
    l.jal   screen_cmd                  # leaves PE2 high
    l.lwz   r5, 0(r1)
    l.lwz   r24, 4(r1)
    l.lwz   r29, 8(r1)
    l.addi  r1, r1, 12
    wr      0xa800, 0                   # 3
    wr      0xc800, 0
    wr      0xa804, 0x00809f00
    wr      0xc80c, 0
    wr      0xc810, (239 << 16) | 319   # 4
    wr      0xc820, (239 << 16) | 319
    wrr     r24, 0xc828
    wrr     r29, 0xc830
    wr      0xc82c, 80
    wr      0xc834, 80
    wr      0xc920, 0x10000             # 5
    wr      0xc924, 0x10000
    wr      0xc928, (239 << 16) | 319
    wr      0xc92c, (239 << 16) | 319
    wrr     r5, 0xc818                  # 6
    wr      0xa840, 320                 # 7
    wr      0xa844, 240
    wr      0xa848, 319
    wr      0xa84c, 239
    wr      0xa854, 2 * 320 * 240 - 1
    wr      0xa85c, 0x02100008
    wr      0xa868, 0
    wr      0xa86c, 0
    wr      0xa800, 0x11                # 8
    wr      0xc800, 3
    wr      0xa800, 0x13
    l.mfspr r25, r0, 0x9804             # 9, with a limit of 100 ms
1:  l.mfspr r31, r0, 0xa804
    li      r30, 0x80000008
    l.and   r31, r31, r30
    l.sfne  r31, r30
    l.bf    2f
    l.mfspr r31, r0, 0xc80c
    l.andi  r31, r31, 1
    l.sfnei r31, 0
    l.bf    3f
2:  l.mfspr r31, r0, 0x9804
    l.sub   r31, r31, r25
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 3300
    l.bf    1b
    l.mfspr r4, r0, 0xa804
    li      r3, frame_fail
    l.jal   show
3:  wr      0xc800, 0
    wr      0xc818, 0
    wr      0xc828, 0
    wr      0xc830, 0
    wr      0xc80c, 0
    wr      0xa804, 0x00800800
    pop
    ret

    .section .words, "a"
filter:
    .rept 8
    .word 0x40000000, 0
    .endr
    .word 0x00004000, 0xff083efb, 0xfc123af8, 0xfa1e31f7, 0xf82729f8, 0xf7311efa, 0xf83a12fc, 0xfb3e08ff
    .rept 8
    .word 0x40000000, 0
    .endr
    .section .bytes, "a"
frame_fail: .asciz "frame did not end, a804 = "
# count of data bytes, command, data
panel:
    .byte 2,0xfd,0x06,0x08, 2,0x61,0x07,0x04, 3,0x62,0x00,0x04,0x40, 3,0x65,0x08,0x10,0x21, 3,0x66,0x08,0x10,0x21
    .byte 2,0x67,0x21,0x40, 4,0x68,0x9f,0x30,0x2a,0x21, 3,0xb1,0x0f,0x02,0x04, 1,0xb4,0x01, 4,0xb5,0x02,0x02,0x0a,0x14
    .byte 5,0xb6,0x44,0x00,0x9f,0x00,0x02, 2,0xe6,0x00,0xff, 6,0xe7,0x01,0x04,0x03,0x03,0x00,0x12, 3,0xe8,0x00,0x50,0x00
    .byte 1,0xec,0x52, 1,0xdf,0x11, 8,0xe0,0x04,0x05,0x0c,0x0f,0x0e,0x10,0x0f,0x16, 8,0xe3,0x16,0x10,0x10,0x0d,0x0e,0x09,0x04,0x05
    .byte 2,0xe1,0x2f,0x76, 2,0xe4,0x75,0x2f, 6,0xe2,0x26,0x1f,0x23,0x36,0x38,0x3f, 6,0xe5,0x3f,0x3a,0x36,0x20,0x27,0x26
    .byte 2,0xf6,0x01,0x30, 3,0xf1,0x01,0x01,0x02, 2,0xfd,0xfa,0xfc, 1,0x3a,0x55, 1,0x35,0x00, 1,0x36,0xa0
    .byte 0,0x11, 0,0x20, 0,0x29, 0xff
