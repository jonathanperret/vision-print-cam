# Paddle game for the camera 211646, in the emulator. Bounce the ball off the paddle; each hit is a point.
# BACK moves left, M moves right, SHUTTER starts again after a miss. The best score is kept in RAM only.
# A start over USB at 96 MHz with the PSRAM running. Code at 0x02000000, bytes at 0x02008000.
# Picture: 320 x 240 NV21 at LUMA (brightness) and CHROMA (colour, grey). Timer 1 at 50 Hz (interrupt line 1, vector 0x50).
    .nodelay
    .equ LUMA,   0x02100000
    .equ CHROMA, 0x02200000
    .equ STATE,  0x02300000       # tick, last tick, paddle x, ball x, ball y, dx, dy, score, dead, best

    .macro li reg, value
    l.movhi \reg, ((\value) >> 16) & 0xffff
    l.ori   \reg, \reg, (\value) & 0xffff
    .endm
    .macro la reg, label
    l.movhi \reg, hi(\label)
    l.ori   \reg, \reg, lo(\label)
    .endm
    .macro wr number, value
    li      r3, \value
    l.mtspr r0, r3, \number
    .endm
    .macro setb number, mask
    l.mfspr r3, r0, \number
    li      r4, \mask
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro clrb number, mask
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro zero first, last
    li      r5, \first
    li      r4, \last
1:  l.mtspr r5, r0, 0
    l.addi  r5, r5, 4
    l.sfleu r5, r4
    l.bf    1b
    .endm
    .macro wait ms
    l.addi  r3, r0, \ms
    l.jal   delay
    .endm

    .section .text
    .global _start
_start:
    l.j     start_real                    # the entry
    l.nop
    l.nop
    l.nop
    .org 0x50                             # the vector 0x50 of base 0x02000000: this stub
    l.j     timer_isr
    l.nop
    l.nop
    l.nop

start_real:
    l.movhi r0, 0
    l.movhi r1, 0x0240                    # stack: top of the PSRAM
    clrb    0x0018, 6
    wr      0x880c, 0x50005               # feed the watchdog
    clrb    0x8000, 0x200                 # PA9 low first (camera/board.md)
    setb    0x8380, 0x200
    clrb    0x8100, 0x200
    clrb    0x8140, 0x200
    clrb    0x8040, 0x200
    clrb    0x81c0, 0x200
    clrb    0x8200, 0x200

# chroma plane: grey (0x80), 320 x 120 bytes, once
    li      r5, CHROMA
    li      r6, 38400
    li      r7, 0x80
chroma_fill:
    l.sb    0(r5), r7
    l.addi  r5, r5, 1
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    chroma_fill

# game state: zero, then the start position
    li      r14, STATE
    l.sw    0(r14), r0
    l.sw    4(r14), r0
    l.sw    28(r14), r0
    l.sw    32(r14), r0
    l.sw    36(r14), r0
    l.addi  r3, r0, 140
    l.sw    8(r14), r3
    l.addi  r3, r0, 100
    l.sw    12(r14), r3
    l.sw    16(r14), r3
    l.addi  r3, r0, 2
    l.sw    20(r14), r3
    l.sw    24(r14), r3

# the chip's side of the screen (camera/screen.md, Set-up 2 and soc/display.md, Set-up 1 to 7)
    clrb    0x8840, 0x02000080
    clrb    0x8348, 0x3c0
    setb    0x8348, 13 << 6
    setb    0x8388, 0x1fe0
    clrb    0x8048, 0x1fe0
    setb    0x8108, 0x1fe0
    setb    0x8390, 0x1e
    clrb    0x8050, 0x16
    setb    0x8050, 0x08
    setb    0x8110, 0x1e
    wr      0xa804, 0x00809f00
    wr      0xa808, 6
    wr      0xa80c, 0x44
    wr      0xa810, 0x090000ff
    wr      0x887c, 0x28
    zero    0xa814, 0xa838
    wr      0xa860, 0
    wr      0xa864, 0
    wr      0xc804, 0xf
    wr      0xc808, 0
    wr      0xc80c, 0
    wr      0xc814, 0
    wr      0xc81c, 0x707
    wr      0xc824, 0
    wr      0xc838, 0x4000
    zero    0xc83c, 0xc878
    li      r5, 0xc880
    li      r4, 0xc91c
    la      r6, filter
filter_word:
    l.lwz   r3, 0(r6)
    l.mtspr r5, r3, 0
    l.addi  r6, r6, 4
    l.addi  r5, r5, 4
    l.sfleu r5, r4
    l.bf    filter_word
    wr      0xa800, 0x11

# the reset line: high 50 ms, low 100 ms, high 50 ms
    l.jal   reset_high
    wait    50
    clrb    0x886c, 0x400
    setb    0x8874, 0x100
    wait    100
    l.jal   reset_high
    wait    50

# the panel's commands from the table
    la      r7, panel
command:
    l.lbz   r6, 0(r7)
    l.sfeqi r6, 0xff
    l.bf    commands_done
    l.lbz   r3, 2(r7)
    l.jal   panel_command
    l.addi  r8, r7, 3
data:
    l.sfeqi r6, 0
    l.bf    data_done
    l.lbz   r3, 0(r8)
    l.jal   panel_data
    l.addi  r8, r8, 1
    l.addi  r6, r6, -1
    l.j     data
data_done:
    l.lbz   r3, 1(r7)
    l.muli  r3, r3, 10
    l.jal   delay
    l.or    r7, r8, r0
    l.j     command
commands_done:

# the backlight (camera/screen.md, Backlight): bit 6 of PMIC register 0x54
    clrb    0x8840, 0x00020000
    setb    0x88e0, 0x40
    setb    0x88e0, 0x140
    l.addi  r3, r0, 0x54
    l.jal   pmic_byte
    l.addi  r3, r0, 0
    l.jal   pmic_byte
    l.ori   r6, r3, 0x40
    clrb    0x88e0, 0x100
    setb    0x88e0, 0x140
    l.addi  r3, r0, 0x55
    l.jal   pmic_byte
    l.or    r3, r6, r0
    l.jal   pmic_byte
    clrb    0x88e0, 0x100

# the timer 1 interrupt: 50 times a second (96 MHz / 50 / 128 - 1 = 14999), line 1 on vector 0x50
    clrb    0x8840, 0x800                 # clock gate of timer 1
    wr      0x9818, 14999
    wr      0x9814, 0
    wr      0x9810, 0x3809
    wr      0x4800, 0
    setb    0x4804, 0                     # bit 1 of 0x4804 clear: vector 0x50 (write below)
    clrb    0x4804, 0x2
    setb    0x4800, 0x2
    wr      0x0050, 0x02000000            # the base of the vectors
    setb    0x0018, 0x4000                # base in 0x0050
    setb    0x0018, 0x2                   # let vector 0x50 in

# ---- the game loop: one frame per tick ----
frame_loop:
wait_tick:
    li      r14, STATE
    l.lwz   r4, 0(r14)
    l.lwz   r6, 4(r14)
    l.sfne  r4, r6
    l.bf    got_tick
    l.jal   feed
    l.j     wait_tick
got_tick:
    l.sw    4(r14), r4

    l.jal   read_key                      # r3 = the ADC value of the keys
    # key code in r6: 0 none, 1 BACK (left), 2 M (right), 3 SHUTTER
    l.sfltui r3, 380
    l.bf    c_low
    li      r7, 600
    l.sfltu r3, r7
    l.bf    c_left
    li      r7, 780
    l.sfltu r3, r7
    l.bf    c_right
    l.j     c_none
c_low:
    li      r7, 200
    l.sfgeu r3, r7
    l.bf    c_fire
    l.j     c_none
c_left:
    l.addi  r6, r0, 1
    l.j     c_done
c_right:
    l.addi  r6, r0, 2
    l.j     c_done
c_fire:
    l.addi  r6, r0, 3
    l.j     c_done
c_none:
    l.addi  r6, r0, 0
c_done:

    l.lwz   r7, 32(r14)                   # dead?
    l.sfnei r7, 0
    l.bf    dead_path

# alive: move the paddle (3 px a frame), keep it on the screen
    l.lwz   r8, 8(r14)
    l.sfeqi r6, 1
    l.bf    p_left
    l.sfeqi r6, 2
    l.bf    p_right
    l.j     p_moved
p_left:
    l.addi  r8, r8, -3
    l.j     p_moved
p_right:
    l.addi  r8, r8, 3
p_moved:
    l.sfgesi r8, 0
    l.bf    p_ok1
    l.addi  r8, r0, 0
p_ok1:
    li      r7, 280
    l.sfleu r8, r7
    l.bf    p_ok2
    l.or    r8, r7, r0
p_ok2:
    l.sw    8(r14), r8

# the ball: move, bounce off the walls and the paddle, score a hit, or miss
    l.lwz   r10, 12(r14)
    l.lwz   r11, 16(r14)
    l.lwz   r12, 20(r14)
    l.lwz   r13, 24(r14)
    l.add   r10, r10, r12
    l.add   r11, r11, r13
    l.sfltsi r10, 0                       # left wall
    l.bnf   b_nx
    l.addi  r10, r0, 0
    l.sub   r12, r0, r12
b_nx:
    li      r7, 316                       # right wall
    l.sfgts r10, r7
    l.bnf   b_nx2
    l.or    r10, r7, r0
    l.sub   r12, r0, r12
b_nx2:
    l.sfltsi r11, 8                       # top wall
    l.bnf   b_ny
    l.addi  r11, r0, 8
    l.sub   r13, r0, r13
b_ny:
    li      r7, 216                       # paddle at line 220 (a 4-px ball from 216 to 221)
    l.sfltu r11, r7
    l.bf    b_nph
    li      r7, 230
    l.sfgeu r11, r7
    l.bf    b_nph
    l.sfgtsi r13, 0
    l.bnf   b_nph
    l.addi  r7, r10, 4
    l.sfltu r7, r8
    l.bf    b_nph
    l.addi  r7, r8, 40
    l.sfgtu r10, r7
    l.bf    b_nph
    l.sub   r13, r0, r13                  # hit: bounce up and score
    l.addi  r11, r0, 216
    l.lwz   r7, 28(r14)
    l.addi  r7, r7, 1
    l.sw    28(r14), r7
b_nph:
    li      r7, 236                       # below the paddle: a miss
    l.sfgtu r11, r7
    l.bnf   b_store
    l.addi  r7, r0, 1
    l.sw    32(r14), r7
    l.lwz   r7, 28(r14)                   # the best score: kept in RAM
    l.lwz   r3, 36(r14)
    l.sfgeu r3, r7
    l.bf    b_store
    l.nop
    l.sw    36(r14), r7
b_store:
    l.sw    12(r14), r10
    l.sw    16(r14), r11
    l.sw    20(r14), r12
    l.sw    24(r14), r13
    l.j     draw

dead_path:
    l.sfeqi r6, 3                         # SHUTTER again: a new game
    l.bnf   draw
    l.nop
    l.sw    28(r14), r0
    l.sw    32(r14), r0
    l.addi  r7, r0, 140
    l.sw    8(r14), r7
    l.addi  r7, r0, 100
    l.sw    12(r14), r7
    l.sw    16(r14), r7
    l.addi  r7, r0, 2
    l.sw    20(r14), r7
    l.sw    24(r14), r7

# ---- the picture: black, the score bar, the paddle, the ball ----
draw:
    l.addi  r3, r0, 0
    l.addi  r4, r0, 0
    l.addi  r5, r0, 320
    l.addi  r6, r0, 240
    l.addi  r7, r0, 16
    l.jal   fill
    l.lwz   r5, 28(r14)                   # the score: 4 px for each point
    l.slli  r5, r5, 2
    l.sfleui r5, 316
    l.bf    sb_ok
    l.addi  r5, r0, 316
sb_ok:
    l.addi  r3, r0, 2
    l.addi  r4, r0, 2
    l.addi  r6, r0, 6
    l.addi  r7, r0, 235
    l.jal   fill
    l.lwz   r3, 8(r14)                    # paddle
    l.addi  r4, r0, 220
    l.addi  r5, r0, 40
    l.addi  r6, r0, 6
    l.addi  r7, r0, 235
    l.jal   fill
    l.lwz   r3, 12(r14)                   # ball
    l.lwz   r4, 16(r14)
    l.addi  r5, r0, 4
    l.addi  r6, r0, 4
    l.addi  r7, r0, 235
    l.jal   fill
    l.lwz   r7, 32(r14)                   # game over: a white box in the middle
    l.sfnei r7, 0
    l.bnf   no_box
    l.addi  r3, r0, 90
    l.addi  r4, r0, 110
    l.addi  r5, r0, 140
    l.addi  r6, r0, 20
    l.addi  r7, r0, 235
    l.jal   fill
no_box:

# ---- the frame: the window, then the picture (camera/screen.md, A picture from start to end) ----
    l.addi  r3, r0, 0x2a                  # columns 0 to 319
    l.jal   panel_command
    l.addi  r3, r0, 0
    l.jal   panel_data
    l.addi  r3, r0, 0
    l.jal   panel_data
    l.addi  r3, r0, 1
    l.jal   panel_data
    l.addi  r3, r0, 0x3f
    l.jal   panel_data
    l.addi  r3, r0, 0x2b                  # lines 0 to 239
    l.jal   panel_command
    l.addi  r3, r0, 0
    l.jal   panel_data
    l.addi  r3, r0, 0
    l.jal   panel_data
    l.addi  r3, r0, 0
    l.jal   panel_data
    l.addi  r3, r0, 0xef
    l.jal   panel_data
    l.addi  r3, r0, 0x2c                  # write memory: the last command
    l.jal   panel_command
    l.jal   pe2_high

    wr      0xa800, 0
    wr      0xc800, 0
    wr      0xa804, 0x00809f00
    wr      0xc80c, 0
    wr      0xc810, 0x00ef013f
    wr      0xc820, 0x00ef013f
    wr      0xc828, LUMA
    wr      0xc830, CHROMA
    wr      0xc82c, 80
    wr      0xc834, 80
    wr      0xc920, 0x10000
    wr      0xc924, 0x10000
    wr      0xc928, 0x00ef013f
    wr      0xc92c, 0x00ef013f
    wr      0xc818, 0x52081
    wr      0xa840, 320
    wr      0xa844, 240
    wr      0xa848, 319
    wr      0xa84c, 239
    wr      0xa854, 2 * 320 * 240 - 1
    wr      0xa85c, 0x02100008
    wr      0xa868, 0
    wr      0xa86c, 0
    wr      0xa800, 0x11
    wr      0xc800, 3
    wr      0xa800, 0x13
    li      r4, 0x80000008
frame_sent:
    l.mfspr r3, r0, 0xa804
    l.and   r3, r3, r4
    l.sfne  r3, r4
    l.bf    frame_sent
frame_made:
    l.mfspr r3, r0, 0xc80c
    l.andi  r3, r3, 1
    l.sfeqi r3, 0
    l.bf    frame_made
    wr      0xc80c, 0
    wr      0xa804, 0x00800800

    l.j     frame_loop

# ---- subroutines (r9 is the return address) ----

# fill(x r3, y r4, w r5, h r6, value r7) in the picture LUMA
fill:
    l.muli  r8, r4, 320
    l.add   r8, r8, r3
    li      r10, LUMA
    l.add   r8, r8, r10
fill_row:
    l.sfeqi r6, 0
    l.bf    fill_done
    l.or    r10, r5, r0
    l.or    r11, r8, r0
fill_px:
    l.sfeqi r10, 0
    l.bf    fill_next
    l.sb    0(r11), r7
    l.addi  r11, r11, 1
    l.addi  r10, r10, -1
    l.j     fill_px
fill_next:
    l.addi  r8, r8, 320
    l.addi  r6, r6, -1
    l.j     fill_row
fill_done:
    l.jr    r9

# the ADC reading of the keys (channel 3): r3
read_key:
    clrb    0x8840, 0x20000000
    wr      0x9170, 0x13
    wr      0x9174, 47                    # 1 MHz at 96 MHz
    l.addi  r4, r0, 300                   # about 14 us
rk_wait:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    rk_wait
    wr      0x9170, 0x93                  # start
    l.addi  r4, r0, 200
rk_wait2:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    rk_wait2
rk_busy:
    l.mfspr r3, r0, 0x9170
    l.andi  r3, r3, 0x40
    l.sfnei r3, 0
    l.bf    rk_busy
    l.mfspr r3, r0, 0x9178
    l.andi  r3, r3, 0x3ff
    l.jr    r9

# timer 1's interrupt: count a tick, acknowledge the timer (its status, bit 5)
timer_isr:
    l.addi  r1, r1, -12
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.sw    8(r1), r5
    li      r3, STATE
    l.lwz   r4, 0(r3)
    l.addi  r4, r4, 1
    l.sw    0(r3), r4
    l.addi  r4, r0, 0x20
    l.mtspr r0, r4, 0x98ac
    l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.lwz   r5, 8(r1)
    l.addi  r1, r1, 12
    l.rfe

feed:
    l.movhi r3, 0x0005
    l.ori   r3, r3, 0x0005
    l.mtspr r0, r3, 0x880c
    l.jr    r9

delay:
    l.sfeqi r3, 0
    l.bf    delay_done
    l.movhi r4, 0x0005
    l.ori   r4, r4, 0x0005
    l.mtspr r0, r4, 0x880c
    l.addi  r4, r0, 16000
delay_turn:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    delay_turn
    l.addi  r3, r3, -1
    l.j     delay
delay_done:
    l.jr    r9

reset_high:
    setb    0x886c, 3
    clrb    0x8874, 0x100
    clrb    0x886c, 0x38000400
    setb    0x886c, 0x10000400
    l.jr    r9

panel_command:
    l.mfspr r4, r0, 0x8010
    l.addi  r5, r0, -5
    l.and   r4, r4, r5
    l.j     panel_byte
panel_data:
    l.mfspr r4, r0, 0x8010
    l.ori   r4, r4, 4
panel_byte:
    l.mtspr r0, r4, 0x8010
    l.addi  r4, r0, 200
1:  l.nop
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.mtspr r0, r3, 0xa858
2:  l.mfspr r4, r0, 0xa804
    l.sfgesi r4, 0
    l.bf    2b
    l.jr    r9
pe2_high:
    l.mfspr r4, r0, 0x8010
    l.ori   r4, r4, 4
    l.mtspr r0, r4, 0x8010
    l.addi  r4, r0, 200
1:  l.nop
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9

pmic_byte:
    l.mtspr r0, r3, 0x88ec
1:  l.mfspr r3, r0, 0x88e0
    l.andi  r3, r3, 8
    l.sfnei r3, 0
    l.bf    1b
    l.mfspr r3, r0, 0x88ec
    l.jr    r9

filter:
    .rept 8
    .word 0x40000000, 0x00000000
    .endr
    .word 0x00004000, 0xff083efb, 0xfc123af8, 0xfa1e31f7, 0xf82729f8, 0xf7311efa, 0xf83a12fc, 0xfb3e08ff
    .rept 8
    .word 0x40000000, 0x00000000
    .endr

    .section .bytes, "a"
panel:
    .byte 2, 0, 0xfd, 0x06, 0x08
    .byte 2, 0, 0x61, 0x07, 0x04
    .byte 3, 0, 0x62, 0x00, 0x04, 0x40
    .byte 3, 0, 0x65, 0x08, 0x10, 0x21
    .byte 3, 0, 0x66, 0x08, 0x10, 0x21
    .byte 2, 0, 0x67, 0x21, 0x40
    .byte 4, 0, 0x68, 0x9f, 0x30, 0x2a, 0x21
    .byte 3, 0, 0xb1, 0x0f, 0x02, 0x04
    .byte 1, 0, 0xb4, 0x01
    .byte 4, 0, 0xb5, 0x02, 0x02, 0x0a, 0x14
    .byte 5, 0, 0xb6, 0x44, 0x00, 0x9f, 0x00, 0x02
    .byte 2, 0, 0xe6, 0x00, 0xff
    .byte 6, 0, 0xe7, 0x01, 0x04, 0x03, 0x03, 0x00, 0x12
    .byte 3, 0, 0xe8, 0x00, 0x50, 0x00
    .byte 1, 0, 0xec, 0x52
    .byte 1, 0, 0xdf, 0x11
    .byte 8, 0, 0xe0, 0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16
    .byte 8, 0, 0xe3, 0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05
    .byte 2, 0, 0xe1, 0x2f, 0x76
    .byte 2, 0, 0xe4, 0x75, 0x2f
    .byte 6, 0, 0xe2, 0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f
    .byte 6, 0, 0xe5, 0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26
    .byte 2, 0, 0xf6, 0x01, 0x30
    .byte 3, 0, 0xf1, 0x01, 0x01, 0x02
    .byte 2, 0, 0xfd, 0xfa, 0xfc
    .byte 1, 0, 0x3a, 0x55
    .byte 1, 0, 0x35, 0x00
    .byte 1, 0, 0x36, 0xa0                # landscape, as one reads
    .byte 0, 20, 0x11                     # out of sleep, then 200 ms
    .byte 0, 0, 0x20
    .byte 0, 1, 0x29                      # on, then 10 ms
    .byte 0xff
