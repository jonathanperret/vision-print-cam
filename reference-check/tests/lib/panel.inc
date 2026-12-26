# The screen: panel (camera/screen.md) and the compositor and screen controller
# (soc/display.md). Routines: l.jal / l.jr r9; they use r3..r8 and the stack.
# The program defines panel_table (see 04-screen-frame.S) and calls panel_init.

# panel_put: r3 = one byte to the bus (single bytes, display.md). Waits for the
# controller to take it (bit 31 of 0xa804). Uses r4.
panel_put:
    l.mtspr r0, r3, 0xa858
1:  l.mfspr r4, r0, 0xa804
    l.srli  r4, r4, 31
    l.sfeqi r4, 0
    l.bf    1b
    l.nop
    l.jr    r9
    l.nop

# panel_cmd: r3 = command byte. PE2 low (command), then about 200 nops (display.md).
panel_cmd:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    CLRBITS 0x8010, 0x4               # PE2 low
    WAIT_TURNS 50                     # ~200 instructions, as display.md asks
    l.lwz   r3, 4(r1)
    l.jal   panel_put
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# panel_data: r3 = data byte. PE2 high (data).
panel_data:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    SETBITS 0x8010, 0x4               # PE2 high
    WAIT_TURNS 50
    l.lwz   r3, 4(r1)
    l.jal   panel_put
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

# panel_reset: screen.md, set-up step 1. The reset line is bit 10 of 0x886c and
# bit 8 of 0x8874 (clocks-power.md, selector 2). High 50 ms, low 100 ms, high 50 ms.
panel_reset:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    # high: 0x886c = (old & ~38000400) | 10000400; clear bit 8 of 0x8874
    l.mfspr r3, r0, 0x886c
    l.movhi r4, hi(~0x38000400)
    l.ori   r4, r4, lo(~0x38000400)
    l.and   r3, r3, r4
    l.movhi r4, hi(0x10000400)
    l.ori   r4, r4, lo(0x10000400)
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x886c
    CLRBITS 0x8874, 0x100
    l.ori   r3, r0, 50
    l.jal   delay_ms
    l.nop
    # low: clear bit 10 of 0x886c; set bit 8 of 0x8874
    CLRBITS 0x886c, 0x400
    SETBITS 0x8874, 0x100
    l.ori   r3, r0, 100
    l.jal   delay_ms
    l.nop
    # high again
    SETBITS 0x886c, 0x400
    CLRBITS 0x8874, 0x100
    l.ori   r3, r0, 50
    l.jal   delay_ms
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# panel_pins: display.md, set-up step 2: 0x8348 bits 9:6 = 13; PC5..PC12 and PE1, PE2,
# PE4 outputs of the screen; PE3 (the tearing line) an input. Uses r3, r4.
panel_pins:
    SETBITS 0x8388, 0x1fe0            # bank C in use: PC5..PC12 (0x8388 is 0x8380 + 8)
    SETBITS 0x8108, 0x1fe0            # their peripheral
    CLRBITS 0x8048, 0x1fe0            # outputs
    SETBITS 0x8390, 0x16              # bank E in use: PE1, PE2, PE4
    SETBITS 0x8110, 0x16
    CLRBITS 0x8050, 0x16              # outputs
    SETBITS 0x8390, 0x8               # PE3 in use, peripheral, input
    SETBITS 0x8110, 0x8
    SETBITS 0x8050, 0x8
    CLRBITS 0x8348, 0x3c0             # selector 16 = 13 (bits 9:6)
    SETBITS 0x8348, 0x340
    l.jr    r9
    l.nop

# panel_init: screen.md "Set-up" steps 1 to 8 for the compositor and the controller,
# then the panel's commands (panel_table, display.md / screen.md). Needs timer 0.
panel_init:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    CLRBITS 0x8840, 0x2000080         # step 1: gates of the screen (bit 25) and compositor (bit 7)
    l.jal   panel_pins
    l.nop
    SETSPR  0xa804, 0x00809f00        # step 3
    SETSPR  0xa808, 6
    SETSPR  0xa80c, 0x44
    SETSPR  0xa810, 0x090000ff
    SETSPR  0x887c, 0x28
    l.ori   r3, r0, 0xa814            # step 4: 0xa814 .. 0xa838 (ten registers), 0xa860, 0xa864
    l.ori   r4, r0, 10
    l.jal   zero_sprs
    l.nop
    SETSPR  0xa860, 0
    SETSPR  0xa864, 0
    SETSPR  0xc804, 0xf               # step 5
    SETSPR  0xc808, 0
    SETSPR  0xc80c, 0
    SETSPR  0xc814, 0
    SETSPR  0xc81c, 0x707
    SETSPR  0xc824, 0
    SETSPR  0xc838, 0x4000
    l.ori   r3, r0, 0xc83c            # 0xc83c .. 0xc878: sixteen registers, zero
    l.ori   r4, r0, 16
    l.jal   zero_sprs
    l.nop
    l.ori   r3, r0, 0xc880            # step 6: the 40 filter words, from .words
    l.jal   filter_words
    l.nop
    SETSPR  0xa800, 0x11              # step 7
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# zero_sprs: r3 = first special register, r4 = how many (step 4 by 4). Uses r5.
zero_sprs:
1:  l.mtspr r3, r0, 0                 # SPR = r3 | 0
    l.addi  r3, r3, 4
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.nop
    l.jr    r9
    l.nop

# filter_words: r3 = first special register (0xc880); 40 words. Words 0..15 and
# 24..39 are 40000000 and 00000000 by turns; 16..23 are the table in .words.
filter_words:
    l.movhi r4, hi(filter_table)
    l.ori   r4, r4, lo(filter_table)
    l.ori   r5, r0, 0                 # index
2:  l.sfgeui r5, 40
    l.bf    3f
    l.nop
    l.sfgeui r5, 16
    l.bnf   4f
    l.nop
    l.sfltui r5, 24
    l.bnf   4f
    l.nop
    l.andi  r6, r5, 0x7               # 16..23: from the table (index - 16)
    l.addi  r6, r5, -16
    l.slli  r6, r6, 2
    l.add   r6, r4, r6
    l.lwz   r7, 0(r6)
    l.j     5f
    l.nop
4:  l.andi  r6, r5, 1                 # even: 40000000, odd: 0
    l.ori   r7, r0, 0
    l.sfeqi r6, 0
    l.bnf   5f
    l.nop
    l.movhi r7, 0x4000
5:  l.mtspr r3, r7, 0
    l.addi  r3, r3, 4
    l.addi  r5, r5, 1
    l.j     2b
    l.nop
3:  l.jr    r9
    l.nop

# panel_init_commands: the panel's set-up, from panel_table: records of
# [count, bytes...] (count bytes, the first one the command), ended by 0.
# Then 11 and a wait of 200 ms, 20, 29 and a wait of 10 ms.
panel_init_commands:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.movhi r10, hi(panel_table)
    l.ori   r10, r10, lo(panel_table)
1:  l.lbz   r11, 0(r10)               # count of this record
    l.sfeqi r11, 0
    l.bf    2f
    l.nop
    l.addi  r10, r10, 1
    l.lbz   r3, 0(r10)                # command
    l.sw    4(r1), r11
    l.jal   panel_cmd
    l.nop
    l.lwz   r11, 4(r1)
    l.addi  r11, r11, -1
    l.addi  r10, r10, 1
3:  l.sfeqi r11, 0
    l.bf    1b
    l.nop
    l.lbz   r3, 0(r10)                # data byte
    l.sw    4(r1), r11
    l.jal   panel_data
    l.nop
    l.lwz   r11, 4(r1)
    l.addi  r11, r11, -1
    l.addi  r10, r10, 1
    l.j     3b
    l.nop
2:  l.ori   r3, r0, 0x11              # out of sleep, then wait 200 ms
    l.jal   panel_cmd
    l.nop
    l.ori   r3, r0, 200
    l.jal   delay_ms
    l.nop
    l.ori   r3, r0, 0x20              # not inverted: use this one (screen.md)
    l.jal   panel_cmd
    l.nop
    l.ori   r3, r0, 0x29              # on, then wait 10 ms
    l.jal   panel_cmd
    l.nop
    l.ori   r3, r0, 10
    l.jal   delay_ms
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop

    .section .words, "a"
filter_table:                          # filter words 16..23 (display.md)
    .word 0x00004000, 0xff083efb, 0xfc123af8, 0xfa1e31f7
    .word 0xf82729f8, 0xf7311efa, 0xf83a12fc, 0xfb3e08ff
    .text
