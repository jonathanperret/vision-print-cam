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

    # ---- draw the picture into the two planes ----
    li      r5, 0x02100000                  # Y plane, 320 x 240
    l.addi  r6, r0, 0
dy:
    l.addi  r7, r0, 0
dx:
    l.sfltui r6, 120
    l.bnf   dbot
    l.muli  r8, r7, 12                      # top half: gradient 0..239
    l.srli  r8, r8, 4
    l.j     dst
dbot:
    l.srli  r8, r7, 5                       # bottom half: checkerboard of 32-pixel squares
    l.srli  r4, r6, 5
    l.xor   r8, r8, r4
    l.andi  r8, r8, 1
    l.sfeqi r8, 0
    l.bf    dblack
    l.addi  r8, r0, 235
    l.j     dst
dblack:
    l.addi  r8, r0, 16
dst:
    l.sb    0(r5), r8
    l.addi  r5, r5, 1
    l.addi  r7, r7, 1
    l.sfltui r7, 320
    l.bf    dx
    l.addi  r6, r6, 1
    l.sfltui r6, 240
    l.bf    dy

    li      r5, 0x02200000                  # VU plane, 160 x 120 pairs, V first (NV21)
    l.addi  r6, r0, 0
cy:
    l.addi  r7, r0, 0
cx:
    l.add   r10, r6, r6                     # pixel row = 2 cy
    l.add   r11, r7, r7                     # pixel column = 2 cx
    l.sfltui r10, 120
    l.bnf   cbot
    l.addi  r8, r0, 0x80                    # top: neutral
    l.addi  r12, r0, 0x80
    l.j     cst
cbot:
    l.srli  r8, r11, 5
    l.srli  r4, r10, 5
    l.xor   r8, r8, r4
    l.andi  r8, r8, 1
    l.sfeqi r8, 0
    l.bf    cneu
    l.addi  r8, r0, 0xb0                    # white squares: V high, U low (pinkish)
    l.addi  r12, r0, 0x70
    l.j     cst
cneu:
    l.addi  r8, r0, 0x80
    l.addi  r12, r0, 0x80
cst:
    l.sb    0(r5), r8
    l.sb    1(r5), r12
    l.addi  r5, r5, 2
    l.addi  r7, r7, 1
    l.sfltui r7, 160
    l.bf    cx
    l.addi  r6, r6, 1
    l.sfltui r6, 120
    l.bf    cy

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

    # ---- the frame (soc/display.md, "From picture to panel", steps 3 to 10) ----
    la      r5, regs_frame
    l.jal   regs
    wr      0xa800, 0x13                    # it goes (step 8 is 0x11, 3, then 0x13)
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
    wr      0xc80c, 0                       # step 10
    wr      0xa804, 0x00800800

    # ---- backlight: PMIC register 0x54 bit 6 (camera/screen.md "Backlight") ----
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

forever:
    wr      0x880c, 0x50005
    wait    100
    l.j     forever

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
