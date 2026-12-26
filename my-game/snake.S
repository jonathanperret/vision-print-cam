# snake.S: a Snake game for the Vision Print Camera 211646 (JT5295).
# For a start over USB with the PSRAM running (the loader's way). Code at 0x02000000, tables and text at 0x02008000.
# Screen: the reference's picture program (docs/hardware/camera/screen.md), one frame per loop pass.
# Timer 1 interrupts 50 times a second (vector 0x50): it counts ticks, reads the keys (ADC channel 3) and sets flags.
# The score (best so far) is kept in SCORE.TXT on the memory card (SD, one data line; FAT16 or FAT32, root directory).
# Registers: r3-r8, r10-r13 are scratch in leaf routines; routines that call others save r9 on the stack;
# r14-r16 are used only by draw_frame's ring loop (paint_cell keeps them) and by find_entry and friends.
    .nodelay

    .equ LUMA,    0x02100000        # NV21 picture: brightness 320 x 240
    .equ CHROMA,  0x02200000        # colour: 320 x 120 pairs (V, U)
    .equ SNAKE,   0x02301000        # ring of 1024 words: cell numbers (y * 32 + x)
    .equ SECBUF,  0x02302000        # one sector of the card
    .equ SECBUF2, 0x02302400        # the score file's sector
    .equ TEXTBUF, 0x02302800        # digits to draw

    .equ V_TICKS,      0x02300000   # timer ticks (50 a second)
    .equ V_EVSTART,    0x02300004   # SHUTTER was pressed
    .equ V_STATE,      0x02300008   # 0 title, 1 playing, 2 game over
    .equ V_HEAD,       0x0230000c   # ring index of the head
    .equ V_TAIL,       0x02300010   # ring index of the tail
    .equ V_LEN,        0x02300014   # snake length (score = length - 3)
    .equ V_DIR,        0x02300018   # direction of the last step: 0 up, 1 down, 2 left, 3 right
    .equ V_NDIR,       0x0230001c   # direction for the next step (keys)
    .equ V_FOOD,       0x02300020   # cell of the food, 0xffff none
    .equ V_BEST,       0x02300024   # best score
    .equ V_LASTSTEP,   0x02300028   # tick of the last step
    .equ V_KCAND,      0x0230002c   # key being read
    .equ V_KCOUNT,     0x02300030   # readings in a row of V_KCAND (3 = pressed)
    .equ V_CARD,       0x02300034   # 1 when the card is mounted
    .equ V_SAVED,      0x02300038   # 1 saved, 2 not saved
    .equ V_VOL,        0x0230003c   # first sector of the volume
    .equ V_SPC,        0x02300040   # sectors per cluster
    .equ V_NFATS,      0x02300044   # number of FAT copies
    .equ V_FATSZ,      0x02300048   # sectors per FAT
    .equ V_FATSTART,   0x0230004c   # first sector of FAT 1
    .equ V_FIRSTDATA,  0x02300050   # first sector of cluster 2
    .equ V_ROOTFIRST,  0x02300054   # first sector of the root directory
    .equ V_ROOTNSECT,  0x02300058   # sectors of the root directory
    .equ V_FAT32,      0x0230005c   # 1 for FAT32
    .equ V_MAXCLUS,    0x02300060   # clusters numbered below this exist
    .equ V_RCA,        0x02300064   # the card's address (from CMD3)
    .equ V_FILECLUS,   0x02300068   # first cluster of SCORE.TXT, 0 none
    .equ V_DIRLBA,     0x0230006c   # sector of the directory entry (found, or a free slot)
    .equ V_DIROFF,     0x02300070   # its offset in the sector
    .equ V_NEWFILE,    0x02300074   # 1 when SCORE.TXT was made by this run
    .equ V_TPTR,       0x02300078   # draw_text: the string
    .equ V_TX,         0x0230007c   # draw_text: x
    .equ V_TY,         0x02300080   # draw_text: y
    .equ V_TS,         0x02300084   # draw_text: scale
    .equ V_SCRATCH,    0x02300088   # a colour, a counter
    .equ V_RSV,        0x0230008c   # reserved sectors
    .equ V_ROOTENT,    0x02300090   # root directory entries
    .equ V_TOT,        0x02300094   # sectors of the volume
    .equ V_FSINFO,     0x02300098   # FAT32: the sector of the free-cluster count
    .equ V_ZEND,       0x02300100   # the variables are cleared up to here

    .macro li reg, value                    # a 32-bit constant
    l.movhi \reg, ((\value) >> 16) & 0xffff
    l.ori   \reg, \reg, (\value) & 0xffff
    .endm
    .macro la reg, label                    # the address of a label
    l.movhi \reg, hi(\label)
    l.ori   \reg, \reg, lo(\label)
    .endm
    .macro ldv reg, addr                    # a variable to a register (uses r10)
    li      r10, \addr
    l.lwz   \reg, 0(r10)
    .endm
    .macro stv reg, addr                    # a register to a variable (uses r10)
    li      r10, \addr
    l.sw    0(r10), \reg
    .endm
    .macro wr number, value                 # register = value (uses r3)
    li      r3, \value
    l.mtspr r0, r3, \number
    .endm
    .macro setb number, mask                # set bits of a register (uses r3, r4)
    l.mfspr r3, r0, \number
    li      r4, \mask
    l.or    r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro clrb number, mask                # clear bits of a register (uses r3, r4)
    l.mfspr r3, r0, \number
    li      r4, ~(\mask)
    l.and   r3, r3, r4
    l.mtspr r0, r3, \number
    .endm
    .macro zero first, last                 # registers first, first + 4, ... last = 0 (uses r4, r5)
    li      r5, \first
    li      r4, \last
1:  l.mtspr r5, r0, 0
    l.addi  r5, r5, 4
    l.sfleu r5, r4
    l.bf    1b
    .endm
    .macro mzero first, last                # memory words first..last (inclusive) = 0 (uses r4, r5)
    li      r5, \first
    li      r4, \last
1:  l.sw    0(r5), r0
    l.addi  r5, r5, 4
    l.sfleu r5, r4
    l.bf    1b
    .endm
    .macro wait ms                          # wait so many milliseconds (uses r3, r4)
    l.addi  r3, r0, \ms
    l.jal   delay
    .endm
    .macro bpb off, size, var               # a field of the boot sector (uses r3, r4)
    li      r3, SECBUF + \off
    l.addi  r4, r0, \size
    l.jal   getle
    stv     r3, \var
    .endm

    .section .text
    .global _start
_start:
# soc/overview.md, "What a program needs": r0, stack, interrupts off, watchdog
    l.movhi r0, 0
    l.movhi r1, 0x0240                      # stack: the top of the PSRAM
    clrb    0x0018, 6                       # interrupts off (bits 1 and 2)
    wr      0x880c, 0x50005
# camera/board.md, "What must not be done": PA9 low, an output, before any other pin
    clrb    0x8000, 0x200
    setb    0x8380, 0x200
    clrb    0x8100, 0x200
    clrb    0x8140, 0x200
    clrb    0x8040, 0x200
    clrb    0x81c0, 0x200
    clrb    0x8200, 0x200
# the instruction cache emptied and on; the data cache stays off
    clrb    0x2000, 1
    wr      0x2008, 0
    setb    0x2000, 1
# the CPU's clock to 144 MHz (soc/clocks-power.md, "PLL1"); the program is entered at 96 MHz
    clrb    0xa004, 0x40                    # USB let go
    wr      0x9800, 0x721                   # timer 0 runs
    wr      0x9808, 0x3fff
    li      r5, 0x112a8800
    l.addi  r6, r0, 0x1123
    l.jal   set_clock

# the variables start at zero (the RAM holds noise at power-on)
    mzero   V_TICKS, V_ZEND - 4

# keys: ADC channel 3 (camera/keys.md, soc/adc.md): clock gate 29 open, divider 71 (1 MHz at 144 MHz)
    clrb    0x8840, 0x20000000
    wr      0x9174, 71
    wr      0x9170, 0x13
    stv     r0, V_KCOUNT
    li      r3, 7
    stv     r3, V_KCAND
    li      r3, 3
    stv     r3, V_NDIR
    stv     r3, V_DIR
# the free-running counter, used as a random number source (soc/timers.md)
    wr      0x9900, 0
    wr      0x9904, 0xffffffff
    wr      0x9908, 0
    wr      0x9900, 0x42

# the timer's interrupt: timer 1, 50 times a second, divider 64 (soc/interrupts.md, timers.md). It reads the keys
# from here on, so a key pressed while the picture is being set up is not lost.
    la      r3, handler
    l.addi  r3, r3, -0x50                   # the stub at 0x50 is one "l.j handler"
    l.srli  r3, r3, 2
    l.sw    0x50(r0), r3
    wr      0x0050, 0                       # vectors at 0
    setb    0x0018, 0x4000                  # bit 14: vectors at the base
    wr      0x4800, 0
    clrb    0x4804, 2                       # line 1 to vector 0x50
    wr      0x98ac, 0x20
    setb    0x4800, 2                       # line 1 on
    setb    0x0018, 2                       # vector 0x50 let in
    clrb    0x8840, 0x800                   # timer 1's clock gate
    wr      0x9810, 0x3009                  # counts and interrupts; divider 64
    wr      0x9818, 44999                   # 144,000,000 / (64 x 45000) = 50 Hz
    wr      0x9814, 0

# camera/screen.md, "Set-up" steps 1 to 7: the chip's side
    clrb    0x8840, 0x02000080              # clock gates 25 and 7
    clrb    0x8348, 0x3c0                   # pin mux, bits 9:6 = 13
    setb    0x8348, 13 << 6
    setb    0x8388, 0x1fe0                  # PC5-PC12: in use, outputs, the peripheral's
    clrb    0x8048, 0x1fe0
    setb    0x8108, 0x1fe0
    setb    0x8390, 0x1e                    # PE1-PE4: in use; PE1, PE2, PE4 outputs, PE3 an input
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
    li      r5, 0xc880                      # the 40 filter words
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

# the reset line, high 50 ms, low 100 ms, high 50 ms; then the maker's commands
    l.jal   reset_high
    wait    50
    clrb    0x886c, 0x400
    setb    0x8874, 0x100
    wait    100
    l.jal   reset_high
    wait    50
    la      r11, panel
    l.jal   run_table

# the memory card (soc/sd.md): set up, find the volume, read the score
    l.jal   sd_init
    l.jal   mount
    l.jal   load_score

    l.jal   start_game                      # the snake is drawn on the title screen
    li      r3, 0
    stv     r3, V_STATE
    l.jal   draw_frame
    l.jal   send_frame
    l.jal   backlight

# ---------------------------------------------------------------- the main loop
main_loop:
    wr      0x880c, 0x50005                 # feed the watchdog
    ldv     r3, V_EVSTART
    l.sfeqi r3, 0
    l.bf    ml_nostart
    stv     r0, V_EVSTART
    ldv     r3, V_STATE
    l.sfeqi r3, 1
    l.bf    ml_nostart                      # SHUTTER while playing does nothing
    l.jal   start_game
ml_nostart:
    ldv     r3, V_STATE
    l.sfeqi r3, 1
    l.bnf   ml_draw
    ldv     r3, V_TICKS
    ldv     r4, V_LASTSTEP
    l.sub   r3, r3, r4
    l.sfgeui r3, 6                          # 6 ticks: 8.3 steps a second
    l.bnf   ml_draw
    ldv     r3, V_LASTSTEP
    l.addi  r3, r3, 6
    stv     r3, V_LASTSTEP
    l.jal   step_game
ml_draw:
    l.jal   draw_frame
    l.jal   send_frame
    l.j     main_loop

# ---------------------------------------------------------------- the timer's interrupt (vector 0x50)
handler:
    l.addi  r1, r1, -36
    l.sw    0(r1), r3
    l.sw    4(r1), r4
    l.sw    8(r1), r5
    l.sw    12(r1), r6
    l.sw    16(r1), r7
    l.sw    20(r1), r8
    l.sw    24(r1), r9
    l.sw    28(r1), r10
    l.addi  r3, r0, 0x20
    l.mtspr r0, r3, 0x98ac                  # timer 1's line is served
    ldv     r3, V_TICKS
    l.addi  r3, r3, 1
    stv     r3, V_TICKS
    l.jal   adc_read                        # r3: the reading of the keys
    l.jal   classify                        # r3: the key
    l.or    r4, r3, r0
    ldv     r5, V_KCAND
    l.sfeq  r4, r5
    l.bnf   isr_new
    ldv     r6, V_KCOUNT
    l.sfeqi r6, 3
    l.bf    isr_done                        # already acted on this press
    l.addi  r6, r6, 1
    stv     r6, V_KCOUNT
    l.sfeqi r6, 3
    l.bnf   isr_done
    l.jal   act_key                         # the press is three readings long: once
    l.j     isr_done
isr_new:
    stv     r4, V_KCAND
    l.addi  r6, r0, 1
    stv     r6, V_KCOUNT
isr_done:
    l.lwz   r3, 0(r1)
    l.lwz   r4, 4(r1)
    l.lwz   r5, 8(r1)
    l.lwz   r6, 12(r1)
    l.lwz   r7, 16(r1)
    l.lwz   r8, 20(r1)
    l.lwz   r9, 24(r1)
    l.lwz   r10, 28(r1)
    l.addi  r1, r1, 36
    l.rfe

# r4 = key (0 DOWN, 1 PRINT, 2 M, 3 BACK, 4 SHUTTER, 5 UP, 6 POWER, 7 none). Leaf.
act_key:
    la      r5, KEYDIR
    l.add   r5, r5, r4
    l.lbz   r6, 0(r5)                       # the direction, 0xfe SHUTTER, 0xff none
    l.sfeqi r6, 0xff
    l.bf    ak_ret
    l.sfeqi r6, 0xfe
    l.bnf   ak_dir
    li      r7, 1
    stv     r7, V_EVSTART
    l.jr    r9
ak_dir:
    ldv     r7, V_DIR
    l.xori  r7, r7, 1                       # the opposite of the moving direction
    l.sfeq  r7, r6
    l.bf    ak_ret                          # no turning back on yourself
    stv     r6, V_NDIR
ak_ret:
    l.jr    r9

# r3 = the reading of ADC channel 3. r3 = the key, 7 when none. Leaf.
classify:
    la      r4, takeas
    l.addi  r5, r0, 0
cl_next:
    l.sfeqi r5, 7
    l.bf    cl_none
    l.lwz   r6, 0(r4)
    l.sub   r7, r3, r6
    l.addi  r7, r7, 29                      # within 29 of the key's value: 0 to 58
    l.sfleui r7, 58
    l.bf    cl_found
    l.addi  r4, r4, 4
    l.addi  r5, r5, 1
    l.j     cl_next
cl_none:
    l.addi  r5, r0, 7
cl_found:
    l.or    r3, r5, r0
    l.jr    r9

# One reading of the keys (soc/adc.md). Returns r3. Leaf.
adc_read:
    wr      0x9170, 0x13                    # channel 3, on, the start bit clear
    wr      0x9170, 0x93                    # the start bit set: a conversion begins
    l.nop
    l.nop
    l.nop
    l.nop
    li      r4, 100000
ar_poll:
    l.mfspr r3, r0, 0x9170
    l.andi  r3, r3, 0x40                    # busy
    l.sfeqi r3, 0
    l.bf    ar_done
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    ar_poll
ar_done:
    l.mfspr r3, r0, 0x9178
    l.andi  r3, r3, 0x3ff
    l.jr    r9

# ---------------------------------------------------------------- the game
# Starts a game: a snake of three cells in the middle, moving right, and food. Non-leaf.
start_game:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    li      r3, SNAKE
    li      r4, 11 * 32 + 10
    l.sw    0(r3), r4
    l.addi  r4, r4, 1
    l.sw    4(r3), r4
    l.addi  r4, r4, 1
    l.sw    8(r3), r4
    stv     r0, V_TAIL
    li      r3, 2
    stv     r3, V_HEAD
    li      r3, 3
    stv     r3, V_LEN
    stv     r3, V_DIR
    stv     r3, V_NDIR
    li      r3, 1
    stv     r3, V_STATE
    stv     r0, V_SAVED
    ldv     r3, V_TICKS
    stv     r3, V_LASTSTEP
    l.jal   place_food
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Is the cell r3 in the snake from ring index r4 to the head? r3 = 1 yes. Leaf.
body_has:
    ldv     r5, V_HEAD
    li      r6, SNAKE
bh_loop:
    l.slli  r7, r4, 2
    l.add   r7, r7, r6
    l.lwz   r8, 0(r7)
    l.sfeq  r8, r3
    l.bf    bh_yes
    l.sfeq  r4, r5
    l.bf    bh_no
    l.addi  r4, r4, 1
    l.andi  r4, r4, 1023
    l.j     bh_loop
bh_yes:
    l.addi  r3, r0, 1
    l.jr    r9
bh_no:
    l.addi  r3, r0, 0
    l.jr    r9

# Puts the food on a free cell, from the free-running counter. Non-leaf.
place_food:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.mfspr r11, r0, 0x9908                 # random-ish start
    li      r13, 704                        # 32 x 22 cells
    l.divu  r14, r11, r13
    l.mul   r14, r14, r13
    l.sub   r11, r11, r14
    l.addi  r12, r0, 0                      # cells tried
pf_probe:
    l.sfeq  r12, r13
    l.bf    pf_none
    l.or    r3, r11, r0
    ldv     r4, V_TAIL
    l.jal   body_has
    l.sfeqi r3, 0
    l.bf    pf_found
    l.addi  r11, r11, 1
    l.sfeq  r11, r13
    l.bnf   pf_nowrap
    l.addi  r11, r0, 0
pf_nowrap:
    l.addi  r12, r12, 1
    l.j     pf_probe
pf_found:
    stv     r11, V_FOOD
    l.j     pf_end
pf_none:
    li      r3, 0xffff
    stv     r3, V_FOOD
pf_end:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# One step of the snake. Non-leaf.
step_game:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    ldv     r3, V_NDIR
    stv     r3, V_DIR
    ldv     r4, V_HEAD                      # the head's cell
    l.slli  r4, r4, 2
    li      r5, SNAKE
    l.add   r5, r5, r4
    l.lwz   r11, 0(r5)
    l.andi  r12, r11, 31                    # x
    l.srli  r13, r11, 5                     # y
    ldv     r4, V_DIR
    l.slli  r4, r4, 2
    la      r5, dxtab
    l.add   r5, r5, r4
    l.lwz   r6, 0(r5)
    la      r5, dytab
    l.add   r5, r5, r4
    l.lwz   r7, 0(r5)
    l.add   r12, r12, r6
    l.add   r13, r13, r7
    l.sfltui r12, 32
    l.bnf   sg_dead
    l.sfltui r13, 22
    l.bnf   sg_dead
    l.slli  r11, r13, 5
    l.add   r11, r11, r12                   # the new head's cell
    ldv     r4, V_FOOD
    l.addi  r15, r0, 0
    l.sfeq  r11, r4
    l.bnf   sg_noeat
    l.addi  r15, r0, 1
sg_noeat:
    ldv     r4, V_TAIL                      # if not eating, the tail leaves first
    l.sfeqi r15, 1
    l.bf    sg_check
    l.addi  r4, r4, 1
    l.andi  r4, r4, 1023
sg_check:
    l.or    r3, r11, r0
    l.jal   body_has
    l.sfeqi r3, 0
    l.bnf   sg_dead
    ldv     r5, V_HEAD
    l.addi  r5, r5, 1
    l.andi  r5, r5, 1023
    stv     r5, V_HEAD
    l.slli  r6, r5, 2
    li      r7, SNAKE
    l.add   r6, r6, r7
    l.sw    0(r6), r11
    l.sfeqi r15, 1
    l.bf    sg_grow
    ldv     r5, V_TAIL
    l.addi  r5, r5, 1
    l.andi  r5, r5, 1023
    stv     r5, V_TAIL
    l.j     sg_end
sg_grow:
    ldv     r5, V_LEN
    l.addi  r5, r5, 1
    stv     r5, V_LEN
    l.jal   place_food
    l.j     sg_end
sg_dead:
    li      r3, 2
    stv     r3, V_STATE
    ldv     r3, V_LEN
    l.addi  r3, r3, -3                      # the score
    ldv     r4, V_BEST
    l.sfgtu r3, r4
    l.bnf   sg_end
    stv     r3, V_BEST
    l.jal   save_score
sg_end:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# ---------------------------------------------------------------- drawing
# The brightness and colour of the whole picture to black (luma 16, chroma 128). Leaf.
clear_screen:
    li      r3, LUMA
    li      r4, LUMA + 76800
    li      r5, 0x10101010
cs_l:
    l.sw    0(r3), r5
    l.addi  r3, r3, 4
    l.sfne  r3, r4
    l.bf    cs_l
    li      r3, CHROMA
    li      r4, CHROMA + 38400
    li      r5, 0x80808080
cs_c:
    l.sw    0(r3), r5
    l.addi  r3, r3, 4
    l.sfne  r3, r4
    l.bf    cs_c
    l.jr    r9

# A 10 x 10 cell at pixel x = r3, y = r4 (both multiples of 10), colour r5: 0 black, 1 green, 2 red, 3 yellow.
# Uses r3 to r13; leaves r14 to r16 alone. Leaf.
paint_cell:
    la      r6, COLTAB
    l.slli  r7, r5, 1
    l.add   r7, r7, r5                      # 3 bytes a colour
    l.add   r6, r6, r7
    l.lbz   r12, 0(r6)                      # Y
    l.lbz   r13, 1(r6)                      # V
    l.lbz   r8, 2(r6)                       # U
    li      r7, 320
    l.mul   r10, r4, r7
    l.add   r10, r10, r3
    li      r7, LUMA
    l.add   r10, r10, r7                    # the luma of the cell's first pixel
    l.srli  r5, r4, 1
    li      r7, 320
    l.mul   r11, r5, r7
    l.add   r11, r11, r3                    # chroma: (y / 2) rows, x bytes into the row
    li      r7, CHROMA
    l.add   r11, r11, r7
    l.addi  r4, r0, 10
pc_lrow:
    l.addi  r5, r0, 10
pc_lpx:
    l.sb    0(r10), r12
    l.addi  r10, r10, 1
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    pc_lpx
    l.addi  r10, r10, 310
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    pc_lrow
    l.addi  r4, r0, 5
pc_crow:
    l.addi  r5, r0, 5
pc_cpx:
    l.sb    0(r11), r13
    l.sb    1(r11), r8
    l.addi  r11, r11, 2
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    pc_cpx
    l.addi  r11, r11, 310
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    pc_crow
    l.jr    r9

# A string at x = r4, y = r5, scale r6 (1 to 4), in white on the picture's brightness. Leaf: uses everything but r0, r1, r2, r9
# (the caller's return address is kept in r9). r3 = the string, NUL-ended.
draw_text:
    stv     r3, V_TPTR
    stv     r4, V_TX
    stv     r5, V_TY
    stv     r6, V_TS
dt_char:
    ldv     r3, V_TPTR
    l.lbz   r11, 0(r3)
    l.sfeqi r11, 0
    l.bf    dt_done
    l.sfeqi r11, 32
    l.bnf   dt_notspace
    l.addi  r4, r0, 36
    l.j     dt_glyph
dt_notspace:
    l.sfgeui r11, 65                        # 'A' and up are letters, below are digits
    l.bnf   dt_digit
    l.addi  r4, r11, -55                    # 'A' is glyph 10
    l.j     dt_glyph
dt_digit:
    l.addi  r4, r11, -48
dt_glyph:
    l.slli  r12, r4, 2
    l.add   r12, r12, r4                    # 5 bytes a glyph
    la      r3, glyphs
    l.add   r12, r12, r3
    l.addi  r13, r0, 0                      # row
dt_row:
    l.add   r3, r12, r13
    l.lbz   r15, 0(r3)                      # the bits of the row: bit 2 is the left column
    l.addi  r14, r0, 0                      # column
dt_col:
    l.addi  r3, r0, 2
    l.sub   r3, r3, r14
    l.srl   r4, r15, r3
    l.andi  r4, r4, 1
    l.sfeqi r4, 0
    l.bf    dt_nopix
    ldv     r4, V_TS                        # a block of scale x scale pixels
    ldv     r3, V_TX
    l.mul   r5, r14, r4
    l.add   r3, r3, r5
    ldv     r5, V_TY
    l.mul   r6, r13, r4
    l.add   r5, r5, r6
    li      r6, 320
    l.mul   r6, r5, r6
    l.add   r6, r6, r3
    li      r7, LUMA
    l.add   r6, r6, r7
    l.or    r7, r4, r0                      # rows left
dt_frow:
    l.or    r10, r6, r0
    l.or    r8, r4, r0                      # pixels left
dt_fpx:
    l.addi  r11, r0, 235
    l.sb    0(r10), r11
    l.addi  r10, r10, 1
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    dt_fpx
    l.addi  r6, r6, 320
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    dt_frow
dt_nopix:
    l.addi  r14, r14, 1
    l.sfnei r14, 3
    l.bf    dt_col
    l.addi  r13, r13, 1
    l.sfnei r13, 5
    l.bf    dt_row
    ldv     r3, V_TX                        # the next letter: 3 columns and a gap
    ldv     r4, V_TS
    l.slli  r5, r4, 2
    l.add   r3, r3, r5
    stv     r3, V_TX
    ldv     r3, V_TPTR
    l.addi  r3, r3, 1
    stv     r3, V_TPTR
    l.j     dt_char
dt_done:
    l.jr    r9

# r3 (0 to 999) to TEXTBUF as three digits and a NUL. Leaf.
fmt3:
    li      r4, TEXTBUF
    l.addi  r5, r0, 100
    l.divu  r6, r3, r5
    l.mul   r7, r6, r5
    l.sub   r3, r3, r7
    l.addi  r6, r6, 48
    l.sb    0(r4), r6
    l.addi  r5, r0, 10
    l.divu  r6, r3, r5
    l.mul   r7, r6, r5
    l.sub   r3, r3, r7
    l.addi  r6, r6, 48
    l.sb    1(r4), r6
    l.addi  r3, r3, 48
    l.sb    2(r4), r3
    l.sb    3(r4), r0
    l.jr    r9

# The picture of the game: the snake, the food, the texts and the score line. Non-leaf.
draw_frame:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.jal   clear_screen
    ldv     r5, V_STATE
    l.sfeqi r5, 2
    l.bf    df_red
    li      r5, 1
    l.j     df_col
df_red:
    li      r5, 2
df_col:
    stv     r5, V_SCRATCH
    ldv     r14, V_TAIL
    ldv     r15, V_HEAD
df_snake:
    l.slli  r16, r14, 2
    li      r3, SNAKE
    l.add   r16, r16, r3
    l.lwz   r16, 0(r16)
    l.andi  r3, r16, 31
    l.muli  r3, r3, 10
    l.srli  r4, r16, 5
    l.muli  r4, r4, 10
    ldv     r5, V_SCRATCH
    l.jal   paint_cell
    l.sfeq  r14, r15
    l.bf    df_food
    l.addi  r14, r14, 1
    l.andi  r14, r14, 1023
    l.j     df_snake
df_food:
    ldv     r3, V_STATE
    l.sfeqi r3, 0
    l.bf    df_texts
    ldv     r16, V_FOOD
    li      r3, 0xffff
    l.sfeq  r16, r3
    l.bf    df_texts
    l.andi  r3, r16, 31
    l.muli  r3, r3, 10
    l.srli  r4, r16, 5
    l.muli  r4, r4, 10
    l.addi  r5, r0, 3
    l.jal   paint_cell
df_texts:
    ldv     r3, V_STATE
    l.sfeqi r3, 0
    l.bf    df_title
    l.sfeqi r3, 2
    l.bf    df_over
    l.j     df_hud
df_title:
    la      r3, str_snake
    li      r4, 122
    li      r5, 30
    li      r6, 4
    l.jal   draw_text
    la      r3, str_hint
    li      r4, 108
    li      r5, 150
    li      r6, 2
    l.jal   draw_text
    la      r3, str_steer
    li      r4, 68
    li      r5, 172
    li      r6, 2
    l.jal   draw_text
    l.j     df_hud
df_over:
    la      r3, str_over
    li      r4, 88
    li      r5, 60
    li      r6, 4
    l.jal   draw_text
    la      r3, str_hint
    li      r4, 108
    li      r5, 110
    li      r6, 2
    l.jal   draw_text
    ldv     r3, V_CARD
    l.sfeqi r3, 0
    l.bf    df_nocard
    ldv     r3, V_SAVED
    l.sfeqi r3, 0
    l.bf    df_nomsg                        # no save was tried: the best score stands
    l.sfeqi r3, 1
    l.bf    df_saved
    la      r3, str_notsaved
    l.j     df_msg
df_nomsg:
    l.j     df_hud
df_saved:
    la      r3, str_saved
    l.j     df_msg
df_nocard:
    la      r3, str_nocard
df_msg:
    li      r4, 100
    li      r5, 176
    li      r6, 2
    l.jal   draw_text
df_hud:
    la      r3, str_score
    li      r4, 8
    li      r5, 224
    li      r6, 2
    l.jal   draw_text
    ldv     r3, V_STATE
    l.sfeqi r3, 0
    l.bf    df_score0
    ldv     r3, V_LEN
    l.addi  r3, r3, -3
    l.j     df_score
df_score0:
    l.addi  r3, r0, 0
df_score:
    l.jal   fmt3
    li      r3, TEXTBUF
    li      r4, 56
    li      r5, 224
    li      r6, 2
    l.jal   draw_text
    la      r3, str_best
    li      r4, 180
    li      r5, 224
    li      r6, 2
    l.jal   draw_text
    ldv     r3, V_BEST
    l.jal   fmt3
    li      r3, TEXTBUF
    li      r4, 228
    li      r5, 224
    li      r6, 2
    l.jal   draw_text
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# ---------------------------------------------------------------- the screen (camera/screen.md)
# Sends one picture: the window commands (2a, 2b, 2c), then the frame in landscape, as one reads (0x36 = a0). Non-leaf.
send_frame:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    la      r11, window
    l.jal   run_table
    l.jal   pe2_high
    wr      0xa800, 0                       # 3
    wr      0xc800, 0
    wr      0xa804, 0x00809f00
    wr      0xc80c, 0
    wr      0xc810, 0x00ef013f              # 4: (240 - 1) << 16, 320 - 1
    wr      0xc820, 0x00ef013f
    wr      0xc828, LUMA
    wr      0xc830, CHROMA
    wr      0xc82c, 80
    wr      0xc834, 80
    wr      0xc920, 0x10000                 # 5: scaler, 1 to 1
    wr      0xc924, 0x10000
    wr      0xc928, 0x00ef013f
    wr      0xc92c, 0x00ef013f
    wr      0xc818, 0x52081                 # 6
    wr      0xa840, 320                     # 7
    wr      0xa844, 240
    wr      0xa848, 319
    wr      0xa84c, 239
    wr      0xa854, 2 * 320 * 240 - 1
    wr      0xa85c, 0x02100008
    wr      0xa868, 0
    wr      0xa86c, 0
    wr      0xa800, 0x11                    # 8: it goes
    wr      0xc800, 3
    wr      0xa800, 0x13
    li      r4, 0x80000008                  # 9: bits 31 and 3 of 0xa804, then bit 0 of 0xc80c
sf_sent:
    l.mfspr r3, r0, 0xa804
    l.and   r3, r3, r4
    l.sfne  r3, r4
    l.bf    sf_sent
sf_made:
    l.mfspr r3, r0, 0xc80c
    l.andi  r3, r3, 1
    l.sfeqi r3, 0
    l.bf    sf_made
    wr      0xc80c, 0                       # 10
    wr      0xa804, 0x00800800
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Runs a table of panel commands at r11: count, wait (10 ms), command, data... ; 0xff ends it. Non-leaf.
run_table:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
rt_entry:
    l.lbz   r12, 0(r11)
    l.sfeqi r12, 0xff
    l.bf    rt_done
    l.lbz   r3, 2(r11)
    l.jal   panel_command
    l.addi  r13, r11, 3
rt_data:
    l.sfeqi r12, 0
    l.bf    rt_data_done
    l.lbz   r3, 0(r13)
    l.jal   panel_data
    l.addi  r13, r13, 1
    l.addi  r12, r12, -1
    l.j     rt_data
rt_data_done:
    l.lbz   r3, 1(r11)
    l.muli  r3, r3, 10
    l.jal   delay
    l.or    r11, r13, r0
    l.j     rt_entry
rt_done:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# The backlight: bit 6 of the PMIC's register 0x54 (camera/power.md, "The bus"). Non-leaf.
backlight:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    clrb    0x8840, 0x00020000              # the bus's clock gate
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
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# The reset line high (camera/screen.md, "Set-up" step 1). Leaf.
reset_high:
    setb    0x886c, 3
    clrb    0x8874, 0x100
    clrb    0x886c, 0x38000400
    setb    0x886c, 0x10000400
    l.jr    r9

# The byte in r3 to the panel as a command (PE2 low) or as data (PE2 high). Leaf: r3 to r5.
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

# r3 to the PMIC's bus, the answer in r3 (camera/power.md, "The bus"). Leaf.
pmic_byte:
    l.mtspr r0, r3, 0x88ec
1:  l.mfspr r3, r0, 0x88e0
    l.andi  r3, r3, 8
    l.sfnei r3, 0
    l.bf    1b
    l.mfspr r3, r0, 0x88ec
    l.jr    r9

# r3 milliseconds at 144 MHz, feeding the watchdog. Leaf: r3 and r4.
delay:
    l.sfeqi r3, 0
    l.bf    delay_done
    l.movhi r4, 0x0005
    l.ori   r4, r4, 0x0005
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

    .balignl 32, 0x15000000                 # l.nop: the next seven instructions in one block of 32 bytes
set_clock:
    l.mtspr r0, r5, 0x885c
    l.mtspr r0, r6, 0x8858
    l.addi  r4, r0, 500
1:  l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.jr    r9

# ---------------------------------------------------------------- the memory card (soc/sd.md)
# A command: r3 = its number, r4 = argument, r5 = kind of reply (1 short, 2 none, 3 long, 5 short and wait).
# r3 = the reply, or -1 for no reply or no answer at all. Leaf.
sdcmd:
    l.addi  r6, r3, 0x40
    l.mtspr r0, r6, 0x9898
    l.mtspr r0, r4, 0x989c
    l.movhi r6, 2
    l.mtspr r0, r6, 0x9884                  # acknowledge bit 17 (command done)
    l.addi  r6, r0, 0x2000
    l.mtspr r0, r6, 0x988c                  # long replies go to on-chip 0x2000
    l.mtspr r0, r5, 0x9884                  # it goes
    li      r7, 2000000
sc_wait:
    l.mfspr r8, r0, 0x9880
    l.srli  r8, r8, 17
    l.andi  r8, r8, 5                       # bit 17: command done, bit 19: no reply
    l.sfnei r8, 0
    l.bf    sc_done
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    sc_wait
    l.addi  r3, r0, -1
    l.jr    r9
sc_done:
    l.andi  r8, r8, 4
    l.sfnei r8, 0
    l.bf    sc_noreply
    l.mfspr r3, r0, 0x989c
    l.j     sc_ack
sc_noreply:
    l.addi  r3, r0, -1
sc_ack:
    l.movhi r6, 2
    l.mtspr r0, r6, 0x9884
    l.jr    r9

# The card: set-up and identification (soc/sd.md, "Set-up" and the example). Non-leaf.
sd_init:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    stv     r0, V_CARD
    clrb    0x8840, 0x00400000              # clock gate 22
    setb    0x9280, 0x1000
    setb    0x8344, 0x10000                 # pin mux 7 = 1
    setb    0x8100, 7                       # PA0-PA2 the peripheral's, pull-ups
    setb    0x8080, 7
    clrb    0x8000, 4                       # PA2 a low output, PA1 an input
    clrb    0x8040, 4
    setb    0x8040, 2
    wr      0x9880, 0
    wr      0x9880, 0x42
    wr      0x9888, 239                     # 600 kHz at 144 MHz, for identifying
    wr      0x9884, 0
    setb    0x9880, 1
    l.addi  r3, r0, 0                       # CMD0: no reply
    l.addi  r4, r0, 0
    l.addi  r5, r0, 2
    l.jal   sdcmd
    l.addi  r3, r0, 8                       # CMD8: the pattern 0x1aa
    li      r4, 0x1aa
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sd_fail
    stv     r0, V_SCRATCH
sd_acmd:                                    # CMD55, ACMD41 until the card is ready
    l.addi  r3, r0, 55
    l.addi  r4, r0, 0
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sd_fail
    l.addi  r3, r0, 41
    li      r4, 0x40ff8000
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sd_fail
    l.sfgesi r3, 0                          # bit 31 clear: not ready yet
    l.bnf   sd_ready
    ldv     r5, V_SCRATCH
    l.addi  r5, r5, 1
    stv     r5, V_SCRATCH
    l.sfltui r5, 1000
    l.bf    sd_acmd
    l.j     sd_fail
sd_ready:
    l.addi  r3, r0, 2                       # CMD2: the identity (long reply)
    l.addi  r4, r0, 0
    l.addi  r5, r0, 3
    l.jal   sdcmd
    l.addi  r3, r0, 3                       # CMD3: the card's address
    l.addi  r4, r0, 0
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sd_fail
    li      r4, 0xffff0000
    l.and   r3, r3, r4
    stv     r3, V_RCA
    l.addi  r3, r0, 9                       # CMD9: the size (long reply)
    ldv     r4, V_RCA
    l.addi  r5, r0, 3
    l.jal   sdcmd
    l.addi  r3, r0, 7                       # CMD7: select the card
    ldv     r4, V_RCA
    l.addi  r5, r0, 5
    l.jal   sdcmd
    l.addi  r3, r0, 16                      # CMD16: 512-byte blocks
    l.addi  r4, r0, 512
    l.addi  r5, r0, 1
    l.jal   sdcmd
    wr      0x9888, 5                       # 24 MHz at 144 MHz
    li      r3, 1
    stv     r3, V_CARD
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
sd_fail:
    stv     r0, V_CARD
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Reads sector r3 into the buffer r4 (16-byte aligned). r3 = 0 ok, 1 error. Non-leaf (soc/sd.md, "Reading sectors").
sd_read:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.addi  r6, r0, 31
    l.mtspr r0, r6, 0x181c                  # the buffer's cache lines invalidated (the data cache is off)
    l.mtspr r0, r4, 0x1814
    l.mtspr r0, r4, 0x9890                  # the DMA address
    li      r6, 0x8000
    l.mtspr r0, r6, 0x9884                  # acknowledge bit 15
    li      r6, 512
    l.mtspr r0, r6, 0x9894
    l.addi  r6, r0, 0x10
    l.mtspr r0, r6, 0x9884                  # bit 4: receive
    clrb    0x9880, 2                       # bit 1 clear
    l.lwz   r4, 4(r1)
    l.addi  r3, r0, 17                      # CMD17: one block
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sr_fail
    li      r7, 2000000
sr_wait:
    l.mfspr r6, r0, 0x9880
    l.andi  r6, r6, 0x8000                  # bit 15: data done
    l.sfnei r6, 0
    l.bf    sr_got
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    sr_wait
    l.j     sr_fail
sr_got:
    li      r6, 0x8000
    l.mtspr r0, r6, 0x9884
    l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, 16
    l.andi  r6, r6, 1                       # bit 16: data error
    l.sfnei r6, 0
    l.bf    sr_fail
    l.addi  r3, r0, 0
    l.j     sr_ret
sr_fail:
    l.addi  r3, r0, 1
sr_ret:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9

# Writes the buffer r4 to sector r3. r3 = 0 ok, 1 error. Non-leaf (soc/sd.md, "Writing sectors").
sd_write:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.sw    8(r1), r4
    l.addi  r3, r0, 24                      # CMD24: one block
    l.lwz   r4, 4(r1)
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sw_fail
    clrb    0x9880, 2
    l.lwz   r6, 8(r1)
    l.mtspr r0, r6, 0x9890                  # the DMA address
    li      r6, 0x8000
    l.mtspr r0, r6, 0x9884                  # acknowledge bit 15
    li      r6, 512
    l.mtspr r0, r6, 0x9894
    l.addi  r6, r0, 0x30
    l.mtspr r0, r6, 0x9884                  # bits 4 and 5: send the block
    li      r7, 2000000
sw_wait:
    l.mfspr r6, r0, 0x9880
    l.andi  r6, r6, 0x8000
    l.sfnei r6, 0
    l.bf    sw_got
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    sw_wait
    l.j     sw_fail
sw_got:
    li      r6, 0x8000
    l.mtspr r0, r6, 0x9884
    l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, 21
    l.andi  r6, r6, 3                       # 2: the card took the block
    l.sfnei r6, 2
    l.bf    sw_fail
    setb    0x9880, 2                       # the card programs the block: wait for bit 20
    li      r7, 2000000
sw_busy:
    l.mfspr r6, r0, 0x9880
    l.srli  r6, r6, 20
    l.andi  r6, r6, 1
    l.sfnei r6, 0
    l.bf    sw_ready
    l.addi  r7, r7, -1
    l.sfnei r7, 0
    l.bf    sw_busy
    l.j     sw_fail
sw_ready:
    clrb    0x9880, 2
    li      r6, 200                         # tries of CMD13
    l.sw    12(r1), r6
sw_stat:
    l.addi  r3, r0, 13                      # CMD13: the card's state, until it takes commands
    ldv     r4, V_RCA
    l.addi  r5, r0, 1
    l.jal   sdcmd
    l.sfeqi r3, -1
    l.bf    sw_fail
    l.andi  r4, r3, 0x1e00
    l.sfeqi r4, 0x800
    l.bf    sw_ok
    l.lwz   r6, 12(r1)
    l.addi  r6, r6, -1
    l.sw    12(r1), r6
    l.sfnei r6, 0
    l.bf    sw_stat
    l.j     sw_fail
sw_ok:
    l.addi  r3, r0, 0
    l.j     sw_ret
sw_fail:
    l.addi  r3, r0, 1
sw_ret:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9

# r3 = address, r4 = bytes (1 to 4), little endian: r3 = the value. Leaf.
getle:
    l.addi  r5, r0, 0
    l.addi  r6, r0, 0
gl_next:
    l.lbz   r7, 0(r3)
    l.sll   r7, r7, r6
    l.or    r5, r5, r7
    l.addi  r3, r3, 1
    l.addi  r6, r6, 8
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    gl_next
    l.or    r3, r5, r0
    l.jr    r9

# Reads the volume: its boot sector (directly, or in the first partition), and the layout it gives. Non-leaf.
mount:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    ldv     r3, V_CARD                      # sd_init found a card, or none (then nothing to do)
    l.sfeqi r3, 0
    l.bf    mt_fail
    l.addi  r3, r0, 0
    li      r4, SECBUF
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   mt_fail
    li      r3, SECBUF + 0x0b
    l.addi  r4, r0, 2
    l.jal   getle
    li      r4, 0x200
    l.sfeq  r3, r4
    l.bnf   mt_partition
    stv     r0, V_VOL                       # a volume with no partition table
    l.j     mt_fields
mt_partition:
    li      r3, SECBUF + 0x1c6              # the first partition's first sector
    l.addi  r4, r0, 4
    l.jal   getle
    stv     r3, V_VOL
    li      r4, SECBUF
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   mt_fail
mt_fields:
    bpb     0x0d, 1, V_SPC
    bpb     0x0e, 2, V_RSV
    bpb     0x10, 1, V_NFATS
    bpb     0x11, 2, V_ROOTENT
    bpb     0x13, 2, V_TOT
    ldv     r3, V_TOT
    l.sfeqi r3, 0
    l.bnf   mt_tot
    bpb     0x20, 4, V_TOT
mt_tot:
    bpb     0x16, 2, V_FATSZ
    ldv     r3, V_FATSZ
    l.sfeqi r3, 0
    l.bnf   mt_fsz
    bpb     0x24, 4, V_FATSZ
mt_fsz:
    ldv     r3, V_ROOTENT                   # FAT32 has no fixed root directory
    l.sfeqi r3, 0
    l.addi  r3, r0, 0
    l.bnf   mt_f32
    l.addi  r3, r0, 1
mt_f32:
    stv     r3, V_FAT32
    ldv     r3, V_ROOTENT                   # sectors of the fixed root directory
    l.slli  r3, r3, 5
    l.addi  r3, r3, 511
    l.srli  r3, r3, 9
    stv     r3, V_ROOTNSECT
    ldv     r4, V_NFATS                     # first sector of the data: rsv + FATs + root
    ldv     r5, V_FATSZ
    l.mul   r4, r4, r5
    ldv     r5, V_RSV
    l.add   r4, r4, r5
    ldv     r5, V_ROOTNSECT
    l.add   r4, r4, r5
    ldv     r5, V_VOL
    l.add   r6, r5, r4
    stv     r6, V_FIRSTDATA
    ldv     r6, V_RSV
    l.add   r6, r6, r5
    stv     r6, V_FATSTART
    ldv     r6, V_TOT                       # clusters: (sectors - data start) / spc + 2
    l.sub   r6, r6, r4
    ldv     r7, V_SPC
    l.divu  r6, r6, r7
    l.addi  r6, r6, 2
    stv     r6, V_MAXCLUS
    ldv     r6, V_FIRSTDATA                 # FAT16: the root directory before the data
    ldv     r7, V_ROOTNSECT
    l.sub   r6, r6, r7
    stv     r6, V_ROOTFIRST
    ldv     r3, V_FAT32
    l.sfeqi r3, 1
    l.bnf   mt_ok
    bpb     0x30, 2, V_FSINFO
    bpb     0x2c, 4, V_SCRATCH              # FAT32: the root directory's first cluster
    ldv     r3, V_SCRATCH
    l.addi  r3, r3, -2
    ldv     r4, V_SPC
    l.mul   r3, r3, r4
    ldv     r5, V_FIRSTDATA
    l.add   r3, r3, r5
    stv     r3, V_ROOTFIRST
    stv     r4, V_ROOTNSECT
mt_ok:
    ldv     r3, V_SPC
    l.sfeqi r3, 0
    l.bf    mt_fail
    ldv     r3, V_FAT32
    l.sfeqi r3, 1
    l.bf    mt_good
    ldv     r3, V_MAXCLUS                   # a FAT12 volume has fewer than 4085 clusters: not handled
    l.sfltui r3, 4087
    l.bf    mt_fail
mt_good:
    li      r3, 1
    stv     r3, V_CARD
    l.addi  r3, r0, 0
    l.j     mt_ret
mt_fail:
    stv     r0, V_CARD
    l.addi  r3, r0, 1
mt_ret:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Looks for SCORE.TXT in the root directory. r3 = 1 found (V_FILECLUS and V_DIRLBA/V_DIROFF of its entry),
# 0 not found (V_DIRLBA/V_DIROFF: the first free entry, or 0). Non-leaf.
find_entry:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    stv     r0, V_FILECLUS
    stv     r0, V_DIRLBA
    l.addi  r16, r0, 0                      # 1 once a free entry is known
    l.addi  r11, r0, 0                      # sector of the root directory
fe_sec:
    ldv     r3, V_ROOTNSECT
    l.sfgeu r11, r3
    l.bf    fe_none
    ldv     r3, V_ROOTFIRST
    l.add   r3, r3, r11
    li      r4, SECBUF
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   fe_none
    l.addi  r12, r0, 0                      # entry in the sector
fe_ent:
    l.sfgeui r12, 16
    l.bf    fe_nextsec
    l.slli  r13, r12, 5
    li      r14, SECBUF
    l.add   r13, r13, r14                   # the entry's address
    l.lbz   r14, 0(r13)
    l.sfeqi r14, 0                          # no entries after this one
    l.bf    fe_free
    l.sfeqi r14, 0xe5                       # deleted
    l.bf    fe_free
    l.addi  r15, r0, 0
fe_cmp:
    la      r5, NAME
    l.add   r5, r5, r15
    l.lbz   r5, 0(r5)
    l.add   r6, r13, r15
    l.lbz   r6, 0(r6)
    l.sfne  r5, r6
    l.bf    fe_nomatch
    l.addi  r15, r15, 1
    l.sfnei r15, 11
    l.bf    fe_cmp
    l.addi  r3, r13, 26                     # found: the first cluster, low part
    l.addi  r4, r0, 2
    l.jal   getle
    stv     r3, V_FILECLUS
    ldv     r3, V_FAT32
    l.sfeqi r3, 1
    l.bnf   fe_lo
    l.addi  r3, r13, 20                     # FAT32: the high part
    l.addi  r4, r0, 2
    l.jal   getle
    l.slli  r3, r3, 16
    ldv     r4, V_FILECLUS
    l.or    r3, r3, r4
    stv     r3, V_FILECLUS
fe_lo:
    ldv     r3, V_ROOTFIRST
    l.add   r3, r3, r11
    stv     r3, V_DIRLBA
    l.slli  r3, r12, 5
    stv     r3, V_DIROFF
    l.addi  r3, r0, 1
    l.j     fe_ret
fe_nomatch:
    l.addi  r12, r12, 1
    l.j     fe_ent
fe_free:
    l.sfeqi r16, 1
    l.bf    fe_skip
    l.addi  r16, r0, 1
    ldv     r3, V_ROOTFIRST
    l.add   r3, r3, r11
    stv     r3, V_DIRLBA
    l.slli  r3, r12, 5
    stv     r3, V_DIROFF
fe_skip:
    l.addi  r12, r12, 1
    l.j     fe_ent
fe_nextsec:
    l.addi  r11, r11, 1
    l.j     fe_sec
fe_none:
    l.addi  r3, r0, 0
fe_ret:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Reads the best score from SCORE.TXT, if there is one. Non-leaf.
load_score:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    ldv     r3, V_CARD
    l.sfeqi r3, 0
    l.bf    ls_done
    l.jal   find_entry
    l.sfeqi r3, 0
    l.bf    ls_done
    ldv     r3, V_FILECLUS
    l.sfeqi r3, 0
    l.bf    ls_done
    ldv     r3, V_FIRSTDATA
    ldv     r4, V_FILECLUS
    l.addi  r4, r4, -2
    ldv     r5, V_SPC
    l.mul   r4, r4, r5
    l.add   r3, r3, r4
    li      r4, SECBUF2
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   ls_done
    li      r11, SECBUF2
    l.addi  r12, r0, 0
ls_digit:
    l.lbz   r13, 0(r11)
    l.addi  r13, r13, -48
    l.sfleui r13, 9
    l.bnf   ls_store
    l.muli  r12, r12, 10
    l.add   r12, r12, r13
    l.addi  r11, r11, 1
    l.j     ls_digit
ls_store:
    stv     r12, V_BEST
ls_done:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Finds a free cluster, marks it as the end of a chain, and returns it in r3 (0 if none). Non-leaf.
alloc_cluster:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.addi  r11, r0, 0                      # sector of the FAT
ac_sec:
    ldv     r3, V_FATSZ
    l.sfgeu r11, r3
    l.bf    ac_fail
    ldv     r3, V_FATSTART
    l.add   r3, r3, r11
    li      r4, SECBUF
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   ac_fail
    l.addi  r12, r0, 0                      # entry in the sector
ac_ent:
    ldv     r13, V_FAT32
    l.sfeqi r13, 1
    l.bnf   ac_16
    l.addi  r13, r0, 128
    l.j     ac_per
ac_16:
    l.addi  r13, r0, 256
ac_per:
    l.sfgeu r12, r13
    l.bf    ac_nextsec
    l.mul   r14, r11, r13
    l.add   r14, r14, r12                   # the cluster
    l.sfltui r14, 2
    l.bf    ac_skip
    ldv     r5, V_MAXCLUS
    l.sfgeu r14, r5
    l.bf    ac_fail
    ldv     r6, V_FAT32
    l.sfeqi r6, 1
    l.bnf   ac_v16
    l.slli  r7, r12, 2
    li      r8, SECBUF
    l.add   r7, r7, r8
    l.lwz   r8, 0(r7)
    li      r6, 0x0fffffff
    l.and   r8, r8, r6
    l.sfeqi r8, 0
    l.bf    ac_found
    l.j     ac_skip
ac_v16:
    l.slli  r7, r12, 1
    li      r8, SECBUF
    l.add   r7, r7, r8
    l.lhz   r8, 0(r7)
    l.sfeqi r8, 0
    l.bf    ac_found
ac_skip:
    l.addi  r12, r12, 1
    l.j     ac_ent
ac_nextsec:
    l.addi  r11, r11, 1
    l.j     ac_sec
ac_found:
    ldv     r6, V_FAT32
    l.sfeqi r6, 1
    l.bnf   ac_eoc16
    li      r8, 0x0fffffff
    l.sw    0(r7), r8
    l.j     ac_write
ac_eoc16:
    li      r8, 0xffff
    l.sh    0(r7), r8
ac_write:
    ldv     r3, V_FATSTART
    l.add   r3, r3, r11
    li      r4, SECBUF
    l.jal   sd_write
    l.sfeqi r3, 0
    l.bnf   ac_fail
    ldv     r3, V_NFATS                     # the second copy, if there is one
    l.sfgeui r3, 2
    l.bnf   ac_done
    ldv     r3, V_FATSTART
    ldv     r4, V_FATSZ
    l.add   r3, r3, r4
    l.add   r3, r3, r11
    li      r4, SECBUF
    l.jal   sd_write
ac_done:
    ldv     r3, V_FAT32                     # FAT32: one cluster fewer free in the FSINFO sector
    l.sfeqi r3, 1
    l.bnf   ac_nofsi
    ldv     r3, V_VOL
    ldv     r4, V_FSINFO
    l.add   r3, r3, r4
    li      r4, TEXTBUF
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   ac_nofsi
    li      r5, TEXTBUF
    l.lwz   r6, 0x1e8(r5)                   # the free count (0xffffffff when unknown)
    li      r7, 0xffffffff
    l.sfeq  r6, r7
    l.bf    ac_nofsi
    l.sfeqi r6, 0
    l.bf    ac_nofsi
    l.addi  r6, r6, -1
    l.sw    0x1e8(r5), r6
    ldv     r3, V_VOL
    ldv     r4, V_FSINFO
    l.add   r3, r3, r4
    li      r4, TEXTBUF
    l.jal   sd_write
ac_nofsi:
    l.or    r3, r14, r0
    l.j     ac_ret
ac_fail:
    l.addi  r3, r0, 0
ac_ret:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# Writes the best score to SCORE.TXT (made if missing). V_SAVED: 1 saved, 2 not. Non-leaf.
save_score:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    stv     r0, V_NEWFILE
    ldv     r3, V_CARD
    l.sfeqi r3, 0
    l.bf    ss_fail
    li      r11, SECBUF2                    # the sector: zeros, then the digits and a line end
    li      r12, SECBUF2 + 512
ss_clr:
    l.sw    0(r11), r0
    l.addi  r11, r11, 4
    l.sfne  r11, r12
    l.bf    ss_clr
    ldv     r3, V_BEST
    l.jal   fmt3
    li      r4, TEXTBUF
    li      r5, SECBUF2
    l.lbz   r6, 0(r4)
    l.sb    0(r5), r6
    l.lbz   r6, 1(r4)
    l.sb    1(r5), r6
    l.lbz   r6, 2(r4)
    l.sb    2(r5), r6
    l.addi  r6, r0, 13
    l.sb    3(r5), r6
    l.addi  r6, r0, 10
    l.sb    4(r5), r6
    ldv     r3, V_FILECLUS
    l.sfeqi r3, 0
    l.bnf   ss_have
    l.jal   find_entry                      # it may have been made since: look again
    ldv     r3, V_FILECLUS
    l.sfeqi r3, 0
    l.bnf   ss_have
    l.jal   alloc_cluster
    l.sfeqi r3, 0
    l.bf    ss_fail
    stv     r3, V_FILECLUS
    li      r3, 1
    stv     r3, V_NEWFILE
ss_have:
    ldv     r3, V_FIRSTDATA
    ldv     r4, V_FILECLUS
    l.addi  r4, r4, -2
    ldv     r5, V_SPC
    l.mul   r4, r4, r5
    l.add   r3, r3, r4
    li      r4, SECBUF2
    l.jal   sd_write
    l.sfeqi r3, 0
    l.bnf   ss_fail
    ldv     r3, V_NEWFILE
    l.sfeqi r3, 0
    l.bf    ss_ok
    ldv     r3, V_DIRLBA                    # a new file: its entry, in the free slot
    l.sfeqi r3, 0
    l.bf    ss_fail
    li      r4, SECBUF
    l.jal   sd_read
    l.sfeqi r3, 0
    l.bnf   ss_fail
    ldv     r5, V_DIROFF
    li      r6, SECBUF
    l.add   r6, r6, r5                      # the entry's address
    l.addi  r11, r0, 0
ss_zero:
    l.add   r7, r6, r11
    l.sb    0(r7), r0
    l.addi  r11, r11, 1
    l.sfnei r11, 32
    l.bf    ss_zero
    l.addi  r11, r0, 0
ss_name:
    la      r7, NAME
    l.add   r7, r7, r11
    l.lbz   r7, 0(r7)
    l.add   r8, r6, r11
    l.sb    0(r8), r7
    l.addi  r11, r11, 1
    l.sfnei r11, 11
    l.bf    ss_name
    l.addi  r7, r0, 0x20
    l.sb    11(r6), r7                      # archive
    ldv     r7, V_FILECLUS
    l.sh    26(r6), r7                      # first cluster, low part
    l.srli  r8, r7, 16
    l.sh    20(r6), r8                      # high part (FAT32)
    li      r7, 512
    l.sw    28(r6), r7                      # size
    ldv     r3, V_DIRLBA
    li      r4, SECBUF
    l.jal   sd_write
    l.sfeqi r3, 0
    l.bnf   ss_fail
ss_ok:
    li      r3, 1
    stv     r3, V_SAVED
    l.j     ss_ret
ss_fail:
    li      r3, 2
    stv     r3, V_SAVED
ss_ret:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9

# ---------------------------------------------------------------- tables (.text: words)
    .balign 4
dxtab:  .word 0, 0, -1, 1                   # the step of each direction: up, down, left, right
dytab:  .word -1, 1, 0, 0
takeas: .word 921, 791, 712, 514, 255, 132, 15   # DOWN, PRINT, M, BACK, SHUTTER, UP, POWER
filter:                                     # soc/display.md, "Set-up": the 40 filter words
    .rept 8
    .word 0x40000000, 0x00000000
    .endr
    .word 0x00004000, 0xff083efb, 0xfc123af8, 0xfa1e31f7, 0xf82729f8, 0xf7311efa, 0xf83a12fc, 0xfb3e08ff
    .rept 8
    .word 0x40000000, 0x00000000
    .endr
    .balign 4

# ---------------------------------------------------------------- bytes at 0x02008000
    .section .bytes, "a"
COLTAB:  .byte 16, 128, 128                 # 0 black
         .byte 145, 34, 54                  # 1 green (the snake)
         .byte 81, 240, 90                  # 2 red (the snake, dead)
         .byte 210, 146, 16                 # 3 yellow (the food)
KEYDIR:  .byte 1, 0xff, 3, 2, 0xfe, 0, 0xff, 0xff   # by key: 0 DOWN, 1 PRINT, 2 M, 3 BACK, 4 SHUTTER, 5 UP, 6 POWER, 7 none
NAME:    .ascii "SCORE   TXT"
window:                                     # camera/screen.md: the window and the start of the picture
    .byte 4, 0, 0x2a, 0x00, 0x00, 0x01, 0x3f
    .byte 4, 0, 0x2b, 0x00, 0x00, 0x00, 0xef
    .byte 0, 0, 0x2c
    .byte 0xff
panel:                                      # camera/screen.md, "Set-up": the maker's settings, then the start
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
    .byte 1, 0, 0x3a, 0x55                  # RGB565
    .byte 1, 0, 0x35, 0x00                  # TE line on
    .byte 1, 0, 0x36, 0xa0                  # landscape, as one reads
    .byte 0, 20, 0x11                       # out of sleep, then 200 ms
    .byte 0, 0, 0x20                        # not inverted
    .byte 0, 1, 0x29                        # on, then 10 ms
    .byte 0xff
str_snake:   .asciz "SNAKE"
str_hint:    .asciz "PRESS SHUTTER"
str_steer:   .asciz "UP DOWN BACK M TO STEER"
str_over:    .asciz "GAME OVER"
str_score:   .asciz "SCORE"
str_best:    .asciz "BEST"
str_saved:   .asciz "SAVED"
str_nocard:  .asciz "NO CARD"
str_notsaved: .asciz "NOT SAVED"
    .balign 4
glyphs:                                     # 3 x 5 letters: 0-9 (glyphs 0-9), A-Z (10-35), space (36); bit 2 is the left column
    .byte 7,5,5,5,7,  2,6,2,2,7,  7,1,7,4,7,  7,1,7,1,7,  5,5,7,1,1
    .byte 7,4,7,1,7,  7,4,7,5,7,  7,1,1,1,1,  7,5,7,5,7,  7,5,7,1,7
    .byte 2,5,7,5,5,  6,5,6,5,6,  3,4,4,4,3,  6,5,5,5,6,  7,4,6,4,7
    .byte 7,4,6,4,4,  3,4,5,5,3,  5,5,7,5,5,  7,2,2,2,7,  1,1,1,5,2
    .byte 5,5,6,5,5,  4,4,4,4,7,  5,7,7,5,5,  5,7,7,7,5,  7,5,5,5,7
    .byte 7,5,7,4,4,  7,5,5,7,1,  6,5,6,5,5,  3,4,2,1,6,  7,2,2,2,2
    .byte 5,5,5,5,7,  5,5,5,5,2,  5,5,7,7,5,  5,5,2,5,5,  5,5,2,2,2
    .byte 7,1,2,4,7,  0,0,0,0,0
