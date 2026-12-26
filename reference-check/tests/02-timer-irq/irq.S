# Item 1 of the reference check: a picture of our own drawing on the screen.
# Written from docs/hardware alone: start-up (soc/programs.md), the screen's pins, chip side,
# reset line, panel commands (camera/screen.md), frame (soc/display.md), backlight (camera/screen.md,
# camera/power.md). Picture: top half a horizontal grey gradient; bottom half a checkerboard of
# 32-pixel squares, black and pinkish white (red tint on the white squares).
# Launched as the BootROM's loader would launch it (96 MHz, PSRAM running): code at 0x02000000.
    .nodelay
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
    .macro field number, mask, value
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    li      r4, \value
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro wait ms
    l.addi  r3, r0, \ms
    l.jal   delay
    .endm

    .section .text
    .global _start
_start:
    l.movhi r0, 0
    l.movhi r1, 0x0240
    clrb    0x0018, 6
    wr      0x880c, 0x50005
    clrb    0x8000, 0x200                   # PA9 low, output, before anything else
    setb    0x8380, 0x200
    clrb    0x8100, 0x200
    clrb    0x8140, 0x200
    clrb    0x8040, 0x200
    clrb    0x81c0, 0x200
    clrb    0x8200, 0x200
    clrb    0x2000, 1                       # instruction cache emptied and on
    wr      0x2008, 0
    setb    0x2000, 1
    clrb    0x1800, 1                       # data cache on, RAM base
    wr      0x1808, 0x02000000
    setb    0x1800, 1
    clrb    0xa004, 0x40                    # USB let go, timer 0 runs
    wr      0x9800, 0x721
    wr      0x9808, 0x3fff
    li      r5, 0x112a8800                  # CPU clock to 144 MHz
    l.addi  r6, r0, 0x1123
    l.jal   set_clock

    # ---- flat background: Y 0x40 (dark grey), VU 0x80 (neutral), word stores ----
    li      r5, 0x02100000
    li      r6, 0x02100000 + 76800
    li      r7, 0x40404040
fy:
    l.sw    0(r5), r7
    l.addi  r5, r5, 4
    l.sfltu r5, r6
    l.bf    fy
    li      r5, 0x02200000
    li      r6, 0x02200000 + 38400
    li      r7, 0x80808080
fc:
    l.sw    0(r5), r7
    l.addi  r5, r5, 4
    l.sfltu r5, r6
    l.bf    fc

    # write both planes back from the data cache (cpu.md, "A range command")
    li      r5, 0x02100000
    li      r6, 0x02100000 + 76800
    l.jal   wb_range
    li      r5, 0x02200000
    li      r6, 0x02200000 + 38400
    l.jal   wb_range

    # ---- chip side (screen.md "Set-up" 1..5, soc/display.md "Set-up") ----
    clrb    0x8840, 0x02020080              # clock gates: screen controller (25), compositor (7), PMIC bus (17)
    setb    0x88e0, 0x40                    # PMIC bus on
    field   0x8348, 0x03c0, 13 << 6         # screen pins: pin mux 13
    setb    0x8388, 0x1fe0                  # PC5..PC12 in use, output, peripheral
    clrb    0x8048, 0x1fe0
    setb    0x8108, 0x1fe0
    setb    0x8390, 0x1e                    # PE1, PE2, PE4 outputs; PE3 (TE) input; all in use, peripheral
    clrb    0x8050, 0x16
    setb    0x8050, 0x08
    setb    0x8110, 0x1e
    la      r5, regs_chip
    l.jal   regs
    wr      0xa800, 0x11                    # screen controller: step 7 of the set-up

    # ---- reset line: high 50 ms, low 100 ms, high 50 ms (screen.md "Set-up" 1) ----
    setb    0x886c, 0x3
    clrb    0x8874, 0x100
    l.mfspr r3, r0, 0x886c
    li      r4, ~0x38000400
    l.and   r3, r3, r4
    li      r4, 0x10000400
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x886c
    wait    50
    clrb    0x886c, 0x400
    setb    0x8874, 0x100
    wait    100
    clrb    0x8874, 0x100
    l.mfspr r3, r0, 0x886c
    li      r4, ~0x38000400
    l.and   r3, r3, r4
    li      r4, 0x10000400
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x886c
    wait    50

    # ---- the panel's commands, as single bytes (PE2 low for a command) ----
    la      r10, panel_tab
pnext:
    l.lbz   r11, 0(r10)
    l.sfeqi r11, 0xff
    l.bf    pdone
    l.lbz   r12, 1(r10)
    l.lbz   r13, 2(r10)
    l.addi  r10, r10, 3
    l.addi  r3, r11, 0
    l.addi  r7, r0, 0
    l.jal   put_byte
pdata:
    l.sfeqi r12, 0
    l.bf    pafter
    l.lbz   r3, 0(r10)
    l.addi  r10, r10, 1
    l.addi  r12, r12, -1
    l.addi  r7, r0, 4
    l.jal   put_byte
    l.j     pdata
pafter:
    l.addi  r3, r13, 0
    l.jal   delay
    l.j     pnext
pdone:
    # where the picture goes: "write memory" last (2a, 2b, then 2c), then PE2 high
    l.addi  r3, r0, 0x2a
    l.addi  r7, r0, 0
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.addi  r7, r0, 4
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.jal   put_byte
    l.addi  r3, r0, 0x01
    l.jal   put_byte
    l.addi  r3, r0, 0x3f
    l.jal   put_byte
    l.addi  r3, r0, 0x2b
    l.addi  r7, r0, 0
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.addi  r7, r0, 4
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.jal   put_byte
    l.addi  r3, r0, 0xef
    l.jal   put_byte
    l.addi  r3, r0, 0x2c
    l.addi  r7, r0, 0
    l.jal   put_byte
    setb    0x8010, 0x4                     # PE2 high: pixels follow as data
    wait    1

    # ---- backlight on (camera/screen.md, "Backlight") ----
    l.jal   pmic_sel
    l.addi  r3, r0, 0x54
    l.jal   pmic_byte
    l.addi  r3, r0, 0
    l.jal   pmic_byte
    l.addi  r12, r3, 0
    l.jal   pmic_desel
    l.jal   pmic_sel
    l.addi  r3, r0, 0x55
    l.jal   pmic_byte
    l.ori   r3, r12, 0x40
    l.jal   pmic_byte
    l.jal   pmic_desel

    # ---- timer 1, 1000 times a second, line 1 to vector 0x50 (soc/timers.md, soc/interrupts.md) ----
    l.sw    0x3f00(r0), r0                 # tick counter, on-chip RAM (not a register): the handler's words
    l.sw    0x3f04(r0), r0                 # flag: square light or dark
    la      r3, handler
    l.addi  r3, r3, -0x50
    l.srli  r3, r3, 2
    l.sw    0x50(r0), r3                    # the stub at on-chip 0x50: l.j handler
    wr      0x0050, 0                       # vectors at base 0 ...
    setb    0x0018, 0x4000                  # ... bit 14
    clrb    0x8840, 0x800                   # timer 1 clock gate open
    wr      0x9810, 0x3809                  # control: divider 128
    wr      0x9818, 1124                    # period: 144,000,000 / 1000 / 128 - 1
    wr      0x9814, 0
    wr      0x4800, 0
    clrb    0x4804, 2                       # line 1 to vector 0x50
    wr      0x98ac, 0x20
    setb    0x4800, 2                       # line 1 on
    setb    0x0018, 2                       # vector 0x50 let in

# ---- the frame loop: the picture is written back, the window and the frame are sent, then again ----
frame_loop:
    li      r6, 0x02100000 + 76800
    li      r5, 0x02100000
    l.jal   wb_range
    li      r5, 0x02200000
    li      r6, 0x02200000 + 38400
    l.jal   wb_range

    # step 4 of "A picture from start to end": where the picture goes, then "write memory" last
    l.addi  r3, r0, 0x2a
    l.addi  r7, r0, 0
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.addi  r7, r0, 4
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.jal   put_byte
    l.addi  r3, r0, 0x01
    l.jal   put_byte
    l.addi  r3, r0, 0x3f
    l.jal   put_byte
    l.addi  r3, r0, 0x2b
    l.addi  r7, r0, 0
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.addi  r7, r0, 4
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.jal   put_byte
    l.addi  r3, r0, 0x00
    l.jal   put_byte
    l.addi  r3, r0, 0xef
    l.jal   put_byte
    l.addi  r3, r0, 0x2c
    l.addi  r7, r0, 0
    l.jal   put_byte
    setb    0x8010, 0x4                     # PE2 high: the pixels are data

    la      r5, regs_frame
    l.jal   regs
    wr      0xa800, 0x13                    # it goes
fwait:
    l.mfspr r3, r0, 0xa804
    li      r4, 0x80000008
    l.and   r3, r3, r4
    l.sfne  r3, r4
    l.bf    fwait
    l.mfspr r3, r0, 0xc80c
    l.andi  r3, r3, 1
    l.sfeqi r3, 0
    l.bf    fwait
    wr      0xc80c, 0
    wr      0xa804, 0x00800800
    wr      0x880c, 0x50005                 # the frame loop feeds the watchdog on every pass
    l.j     frame_loop

# The interrupt handler, vector 0x50: saves every register it changes (r3..r8) and restores them.
# Every 500 ticks (half a second) it flips a 64 x 64 square in the middle of the picture, light or dark.
handler:
    l.addi  r1, r1, -24
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.sw    8(r1), r5
    l.sw    12(r1), r6
    l.sw    16(r1), r7
    l.sw    20(r1), r8
    l.addi  r3, r0, 0x20
    l.mtspr r0, r3, 0x98ac                  # acknowledge timer 1
    l.ori   r4, r0, 0x3f00
    l.lwz   r3, 0(r4)
    l.addi  r3, r3, 1
    l.sw    0(r4), r3                       # the tick
    l.addi  r5, r0, 500
    l.sfeq  r3, r5
    l.bnf   handler_done
    l.sw    0(r4), r0                       # 500 ticks: count again, and toggle the square
    l.lwz   r5, 4(r4)
    l.xori  r5, r5, 1
    l.sw    4(r4), r5
    l.addi  r8, r0, 0x20                    # dark, or
    l.sfeqi r5, 0
    l.bf    square
    l.addi  r8, r0, 0xf0                    # light
square:
    li      r5, 0x02100000 + 88 * 320 + 128 # top left of the square: row 88, column 128
    l.addi  r6, r0, 0
sq_row:
    l.addi  r7, r0, 0
sq_col:
    l.sb    0(r5), r8
    l.addi  r5, r5, 1
    l.addi  r7, r7, 1
    l.sfltui r7, 64
    l.bf    sq_col
    l.addi  r5, r5, 256                     # the rest of the row: 320 - 64
    l.addi  r6, r6, 1
    l.sfltui r6, 64
    l.bf    sq_row
handler_done:
    l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.lwz   r5, 8(r1)
    l.lwz   r6, 12(r1)
    l.lwz   r7, 16(r1)
    l.lwz   r8, 20(r1)
    l.addi  r1, r1, 24
    l.rfe

# ---- leaf routines: they use r3..r7 and r9 only ----

# r3 = byte, r7 = 0 for a command, 4 for data (PE2 is bit 2 of 0x8010)
put_byte:
    l.mfspr r4, r0, 0x8010
    l.addi  r5, r0, -5
    l.and   r4, r4, r5
    l.or    r4, r4, r7
    l.mtspr r0, r4, 0x8010
    l.addi  r6, r0, 100                     # about 200 l.nop for the line to settle
pb_wait:
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    pb_wait
    l.mtspr r0, r3, 0xa858
pb_ready:
    l.mfspr r4, r0, 0xa804
    l.sfltsi r4, 0                          # bit 31: ready for the next byte
    l.bnf   pb_ready
    l.jr    r9

# r3 milliseconds at 144 MHz; feeds the watchdog every millisecond
delay:
    l.sfeqi r3, 0
    l.bf    delay_done
    li      r4, 0x50005
    l.mtspr r0, r4, 0x880c
    l.addi  r4, r0, 24000
delay_turn:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    delay_turn
    l.addi  r3, r3, -1
    l.j     delay
delay_done:
    l.jr    r9

# r5 = table of (register, value) pairs in code, ended by a register of 0
regs:
    l.lwz   r6, 0(r5)
    l.sfeqi r6, 0
    l.bf    regs_done
    l.lwz   r7, 4(r5)
    l.mtspr r6, r7, 0
    l.addi  r5, r5, 8
    l.j     regs
regs_done:
    l.jr    r9

# PMIC bus (camera/power.md, "The bus"); r3 in, r3 out
pmic_sel:
    l.mfspr r4, r0, 0x88e0
    l.ori   r4, r4, 0x140
    l.mtspr r0, r4, 0x88e0
    l.jr    r9
pmic_desel:
    l.mfspr r4, r0, 0x88e0
    l.addi  r5, r0, -257
    l.and   r4, r4, r5
    l.mtspr r0, r4, 0x88e0
    l.jr    r9
pmic_byte:
    l.mtspr r0, r3, 0x88ec
pmic_busy:
    l.mfspr r4, r0, 0x88e0
    l.andi  r4, r4, 8
    l.sfnei r4, 0
    l.bf    pmic_busy
    l.mfspr r3, r0, 0x88ec
    l.jr    r9

# cpu.md "A range command": write back the lines from r5 to r6 (exclusive)
wb_range:
    l.addi  r4, r0, -16
    l.and   r5, r5, r4
wb_loop:
    l.sub   r3, r6, r5
    l.sfleui r3, 4096
    l.bf    wb_cmd
    l.addi  r3, r0, 4096
wb_cmd:
    l.addi  r3, r3, -1
    l.srli  r3, r3, 4
    l.mtspr r0, r3, 0x181c
    l.mtspr r0, r5, 0x180c
    l.addi  r5, r5, 4096
    l.sfltu r5, r6
    l.bf    wb_loop
    l.jr    r9

# the chip's set-up of the screen, and the frame: (register, value)
    .balignl 4, 0x15000000
regs_chip:
    .word 0xa804, 0x00809f00
    .word 0xa808, 6
    .word 0xa80c, 0x44
    .word 0xa810, 0x090000ff
    .word 0x887c, 0x28
    .word 0xa814, 0
    .word 0xa818, 0
    .word 0xa81c, 0
    .word 0xa820, 0
    .word 0xa824, 0
    .word 0xa828, 0
    .word 0xa82c, 0
    .word 0xa830, 0
    .word 0xa834, 0
    .word 0xa838, 0
    .word 0xa860, 0
    .word 0xa864, 0
    .word 0xc804, 0xf
    .word 0xc808, 0
    .word 0xc80c, 0
    .word 0xc814, 0
    .word 0xc81c, 0x707
    .word 0xc824, 0
    .word 0xc838, 0x4000
    .word 0xc83c, 0
    .word 0xc840, 0
    .word 0xc844, 0
    .word 0xc848, 0
    .word 0xc84c, 0
    .word 0xc850, 0
    .word 0xc854, 0
    .word 0xc858, 0
    .word 0xc85c, 0
    .word 0xc860, 0
    .word 0xc864, 0
    .word 0xc868, 0
    .word 0xc86c, 0
    .word 0xc870, 0
    .word 0xc874, 0
    .word 0xc878, 0
    .word 0xc880, 0x40000000
    .word 0xc884, 0
    .word 0xc888, 0x40000000
    .word 0xc88c, 0
    .word 0xc890, 0x40000000
    .word 0xc894, 0
    .word 0xc898, 0x40000000
    .word 0xc89c, 0
    .word 0xc8a0, 0x40000000
    .word 0xc8a4, 0
    .word 0xc8a8, 0x40000000
    .word 0xc8ac, 0
    .word 0xc8b0, 0x40000000
    .word 0xc8b4, 0
    .word 0xc8b8, 0x40000000
    .word 0xc8bc, 0
    .word 0xc8c0, 0x00004000
    .word 0xc8c4, 0xff083efb
    .word 0xc8c8, 0xfc123af8
    .word 0xc8cc, 0xfa1e31f7
    .word 0xc8d0, 0xf82729f8
    .word 0xc8d4, 0xf7311efa
    .word 0xc8d8, 0xf83a12fc
    .word 0xc8dc, 0xfb3e08ff
    .word 0xc8e0, 0x40000000
    .word 0xc8e4, 0
    .word 0xc8e8, 0x40000000
    .word 0xc8ec, 0
    .word 0xc8f0, 0x40000000
    .word 0xc8f4, 0
    .word 0xc8f8, 0x40000000
    .word 0xc8fc, 0
    .word 0xc900, 0x40000000
    .word 0xc904, 0
    .word 0xc908, 0x40000000
    .word 0xc90c, 0
    .word 0xc910, 0x40000000
    .word 0xc914, 0
    .word 0xc918, 0x40000000
    .word 0xc91c, 0
    .word 0, 0

regs_frame:
    .word 0xa800, 0
    .word 0xc800, 0
    .word 0xa804, 0x00809f00
    .word 0xc80c, 0
    .word 0xc810, 0x00ef013f
    .word 0xc820, 0x00ef013f
    .word 0xc828, 0x02100000
    .word 0xc830, 0x02200000
    .word 0xc82c, 80
    .word 0xc834, 80
    .word 0xc920, 0x10000
    .word 0xc924, 0x10000
    .word 0xc928, 0x00ef013f
    .word 0xc92c, 0x00ef013f
    .word 0xc818, 0x52081
    .word 0xa840, 320
    .word 0xa844, 240
    .word 0xa848, 319
    .word 0xa84c, 239
    .word 0xa854, 0x257ff
    .word 0xa85c, 0x02100008
    .word 0xa868, 0
    .word 0xa86c, 0
    .word 0xa800, 0x11
    .word 0xc800, 3
    .word 0, 0

    .balignl 32, 0x15000000                 # l.nop: the clock change runs from one block of 32 bytes
set_clock:
    l.mtspr r0, r5, 0x885c
    l.mtspr r0, r6, 0x8858
    l.addi  r4, r0, 500
sc_wait:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    sc_wait
    l.jr    r9

    .section .bytes, "a"
# command, data count, wait in ms after it, the data; 0xff ends. Order and values: camera/screen.md "Set-up", 36 = a0
panel_tab:
    .byte 0xfd, 2, 0, 0x06, 0x08
    .byte 0x61, 2, 0, 0x07, 0x04
    .byte 0x62, 3, 0, 0x00, 0x04, 0x40
    .byte 0x65, 3, 0, 0x08, 0x10, 0x21
    .byte 0x66, 3, 0, 0x08, 0x10, 0x21
    .byte 0x67, 2, 0, 0x21, 0x40
    .byte 0x68, 4, 0, 0x9f, 0x30, 0x2a, 0x21
    .byte 0xb1, 3, 0, 0x0f, 0x02, 0x04
    .byte 0xb4, 1, 0, 0x01
    .byte 0xb5, 4, 0, 0x02, 0x02, 0x0a, 0x14
    .byte 0xb6, 5, 0, 0x44, 0x00, 0x9f, 0x00, 0x02
    .byte 0xe6, 2, 0, 0x00, 0xff
    .byte 0xe7, 6, 0, 0x01, 0x04, 0x03, 0x03, 0x00, 0x12
    .byte 0xe8, 3, 0, 0x00, 0x50, 0x00
    .byte 0xec, 1, 0, 0x52
    .byte 0xdf, 1, 0, 0x11
    .byte 0xe0, 8, 0, 0x04, 0x05, 0x0c, 0x0f, 0x0e, 0x10, 0x0f, 0x16
    .byte 0xe3, 8, 0, 0x16, 0x10, 0x10, 0x0d, 0x0e, 0x09, 0x04, 0x05
    .byte 0xe1, 2, 0, 0x2f, 0x76
    .byte 0xe4, 2, 0, 0x75, 0x2f
    .byte 0xe2, 6, 0, 0x26, 0x1f, 0x23, 0x36, 0x38, 0x3f
    .byte 0xe5, 6, 0, 0x3f, 0x3a, 0x36, 0x20, 0x27, 0x26
    .byte 0xf6, 2, 0, 0x01, 0x30
    .byte 0xf1, 3, 0, 0x01, 0x01, 0x02
    .byte 0xfd, 2, 0, 0xfa, 0xfc
    .byte 0x3a, 1, 0, 0x55
    .byte 0x35, 1, 0, 0x00
    .byte 0x36, 1, 0, 0xa0
    .byte 0x11, 0, 200
    .byte 0x20, 0, 0
    .byte 0x29, 0, 10
    .byte 0xff
