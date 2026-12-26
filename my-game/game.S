# Catch: a paddle at the bottom of the screen, blocks falling from the top.
# BACK moves the paddle left, M moves it right. A block caught scores 1;
# a block missed resets the score to 0.
# Pace: frames every 1024 ticks of timer 0 (32768 Hz), polled, not interrupts.
# Picture: NV21 in the PSRAM (Y at 0x02100000, C at 0x02130000), sent as in
# docs/hardware/camera/screen.md ("A picture from start to end"). The panel is
# not initialised here: the emulator starts a RAM program with it set up.
# Save to the card: not done.

    .nodelay
    .section .text
    .global _start
_start:
    l.movhi r1, 0x0240            # stack at the top of the PSRAM
    l.jal   clearchroma
    l.ori   r14, r0, 140          # paddle x (0..280)
    l.ori   r15, r0, 40           # block x
    l.ori   r16, r0, 0            # block y
    l.ori   r17, r0, 0            # score
    l.ori   r18, r0, 0x1357       # rng state
    l.ori   r19, r0, 0            # last timer count

loop:
    l.jal   feed
    l.jal   pace
    l.jal   readkeys
    l.jal   update
    l.jal   draw
    l.jal   sendframe
    l.j     loop

# ---- watchdog: 0x880c = 0x50005 (1.8 s more)
feed:
    l.movhi r3, 0x0005
    l.ori   r3, r3, 0x0005
    l.mtspr r0, r3, 0x880c
    l.jr    r9

# ---- wait until timer 0 has counted 1024 steps (31 ms) since the last frame
pace:
    l.mfspr r3, r0, 0x9804
    l.andi  r3, r3, 0x3fff
    l.sub   r4, r3, r19
    l.andi  r4, r4, 0x3fff
    l.sfltui r4, 1024
    l.bf    pace
    l.or    r19, r3, r3
    l.jr    r9

# ---- read the keys: ADC channel 3; result in r22 (0..1023)
readkeys:
    l.mfspr r3, r0, 0x8840        # clock gate of the ADC (bit 29) open
    l.movhi r4, 0xdfff
    l.ori   r4, r4, 0xffff
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x8840
    l.ori   r3, r0, 47            # divider for 96 MHz
    l.mtspr r0, r3, 0x9174
    l.ori   r3, r0, 0x13          # on, channel 3
    l.mtspr r0, r3, 0x9170
    l.ori   r4, r0, 300           # settle the input
rk_settle:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    rk_settle
    l.ori   r3, r0, 0x93          # start
    l.mtspr r0, r3, 0x9170
    l.ori   r4, r0, 50            # busy goes up a few instructions after the start
rk_wait0:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    rk_wait0
rk_busy:                          # wait while busy (bit 6)
    l.mfspr r3, r0, 0x9170
    l.andi  r3, r3, 0x40
    l.sfnei r3, 0
    l.bf    rk_busy
    l.mfspr r22, r0, 0x9178
    l.andi  r22, r22, 0x3ff
    l.jr    r9

# ---- game logic
update:
    l.sfltsi r22, 490             # BACK, about 514: left
    l.bf    k1
    l.sfgtsi r22, 540
    l.bf    k1
    l.addi  r14, r14, -4
k1:
    l.sfltsi r22, 690             # M, about 712: right
    l.bf    k2
    l.sfgtsi r22, 730
    l.bf    k2
    l.addi  r14, r14, 4
k2:
    l.sfltsi r14, 0
    l.bf    c0
    l.sfgtsi r14, 280
    l.bf    c1
    l.j     cdone
c0:
    l.ori   r14, r0, 0
    l.j     cdone
c1:
    l.ori   r14, r0, 280
cdone:
    l.addi  r16, r16, 3           # the block falls
    l.sfltsi r16, 216
    l.bf    udone
    l.addi  r23, r15, 8           # caught if the block overlaps the paddle
    l.sfgts r23, r14
    l.bnf   miss
    l.addi  r24, r14, 40
    l.sflts r15, r24
    l.bnf   miss
    l.addi  r17, r17, 1
    l.j     respawn
miss:
    l.ori   r17, r0, 0
respawn:
    l.ori   r16, r0, 0
    l.slli  r23, r18, 13          # xorshift
    l.xor   r18, r18, r23
    l.srli  r23, r18, 17
    l.xor   r18, r18, r23
    l.slli  r23, r18, 5
    l.xor   r18, r18, r23
    l.srli  r23, r18, 3
    l.andi  r23, r23, 0xff
    l.addi  r15, r23, 20          # x in 20..275
udone:
    l.jr    r9

# ---- draw the picture into the Y plane (grey background via the C plane)
draw:
    l.or    r25, r9, r0
    l.jal   clearY
    l.or    r3, r14, r14          # paddle: 40 x 6 at y 220
    l.ori   r4, r0, 220
    l.ori   r5, r0, 40
    l.ori   r6, r0, 6
    l.ori   r7, r0, 0xff
    l.jal   fillrect
    l.or    r3, r15, r15          # block: 8 x 8
    l.or    r4, r16, r16
    l.ori   r5, r0, 8
    l.ori   r6, r0, 8
    l.ori   r7, r0, 0xff
    l.jal   fillrect
    l.jr    r25

clearY:
    l.movhi r5, 0x0210
    l.ori   r6, r0, 19200         # 76800 bytes as words
cy_loop:
    l.sw    0(r5), r0
    l.addi  r5, r5, 4
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    cy_loop
    l.jr    r9

# fillrect: r3 x, r4 y, r5 w, r6 h, r7 value; uses r8, r10, r12, r13
fillrect:
    l.movhi r8, 0x0210
    l.muli  r10, r4, 320
    l.add   r8, r8, r10
    l.add   r8, r8, r3
    l.or    r12, r6, r6
fr_row:
    l.sfeqi r12, 0
    l.bf    fr_done
    l.or    r13, r5, r5
    l.or    r10, r8, r8
fr_col:
    l.sfeqi r13, 0
    l.bf    fr_cdone
    l.sb    0(r10), r7
    l.addi  r10, r10, 1
    l.addi  r13, r13, -1
    l.j     fr_col
fr_cdone:
    l.addi  r8, r8, 320
    l.addi  r12, r12, -1
    l.j     fr_row
fr_done:
    l.jr    r9

clearchroma:
    l.movhi r5, 0x0213
    l.movhi r4, 0x8080
    l.ori   r4, r4, 0x8080
    l.ori   r6, r0, 9600          # 38400 bytes as words, grey
cc_loop:
    l.sw    0(r5), r4
    l.addi  r5, r5, 4
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    cc_loop
    l.jr    r9

# ---- send the frame to the panel
sendframe:
    l.or    r26, r9, r0
    l.movhi r5, hi(regtable)      # the compositor's registers (steps 3 to 7)
    l.ori   r5, r5, lo(regtable)
    l.ori   r6, r0, 23
sf_tab:
    l.lwz   r3, 0(r5)
    l.lwz   r4, 4(r5)
    l.mtspr r3, r4, 0
    l.addi  r5, r5, 8
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    sf_tab
    l.ori   r3, r0, 0x20          # not inverted, display on
    l.ori   r4, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 0x29
    l.jal   pbyte
    l.ori   r3, r0, 0x36          # panel: order a0 (landscape)
    l.ori   r4, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 0xa0
    l.ori   r4, r0, 1
    l.jal   pbyte
    l.ori   r3, r0, 0x2a          # columns 0..319
    l.ori   r4, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 0
    l.ori   r4, r0, 1
    l.jal   pbyte
    l.ori   r3, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 1
    l.jal   pbyte
    l.ori   r3, r0, 0x3f
    l.jal   pbyte
    l.ori   r3, r0, 0x2b          # rows 0..239
    l.ori   r4, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 0
    l.ori   r4, r0, 1
    l.jal   pbyte
    l.ori   r3, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 0
    l.jal   pbyte
    l.ori   r3, r0, 0xef
    l.jal   pbyte
    l.ori   r3, r0, 0x2c          # write memory: the last command
    l.ori   r4, r0, 0
    l.jal   pbyte
    l.mfspr r5, r0, 0x8010        # PE2 high: data
    l.ori   r5, r5, 4
    l.mtspr r0, r5, 0x8010
    l.ori   r3, r0, 0xa800        # start the frame
    l.ori   r4, r0, 0x11
    l.mtspr r3, r4, 0
    l.ori   r3, r0, 0xc800
    l.ori   r4, r0, 3
    l.mtspr r3, r4, 0
    l.ori   r3, r0, 0xa800
    l.ori   r4, r0, 0x13
    l.mtspr r3, r4, 0
sf_wait:                          # done: bit 3 of 0xa804 and bit 0 of 0xc80c
    l.mfspr r5, r0, 0xa804
    l.andi  r5, r5, 8
    l.sfeqi r5, 0
    l.bf    sf_wait
    l.mfspr r5, r0, 0xc80c
    l.andi  r5, r5, 1
    l.sfeqi r5, 0
    l.bf    sf_wait
    l.ori   r3, r0, 0xc80c        # acknowledge
    l.mtspr r3, r0, 0
    l.ori   r3, r0, 0xa804
    l.movhi r4, 0x0080
    l.ori   r4, r4, 0x0800
    l.mtspr r3, r4, 0
    l.jr    r26

# pbyte: r3 = byte to the panel, r4 = 0 command (PE2 low), 1 data (PE2 high)
pbyte:
    l.mfspr r5, r0, 0x8010
    l.sfeqi r4, 0
    l.bf    pb_cmd
    l.ori   r5, r5, 4
    l.j     pb_set
pb_cmd:
    l.addi  r6, r0, -5
    l.and   r5, r5, r6
pb_set:
    l.mtspr r0, r5, 0x8010
    l.mtspr r0, r3, 0xa858
pb_wait:
    l.mfspr r5, r0, 0xa804
    l.srli  r5, r5, 31
    l.sfeqi r5, 0
    l.bf    pb_wait
    l.jr    r9

    .balign 4
regtable:
    .word 0xa800, 0
    .word 0xc800, 0
    .word 0xa804, 0x00809f00
    .word 0xc80c, 0
    .word 0xc810, 0x00ef013f
    .word 0xc820, 0x00ef013f
    .word 0xc828, 0x02100000
    .word 0xc830, 0x02130000
    .word 0xc82c, 80
    .word 0xc834, 80
    .word 0xc920, 0x00010000
    .word 0xc924, 0x00010000
    .word 0xc928, 0x00ef013f
    .word 0xc92c, 0x00ef013f
    .word 0xc818, 0x00052081
    .word 0xa840, 320
    .word 0xa844, 240
    .word 0xa848, 319
    .word 0xa84c, 239
    .word 0xa854, 0x000257ff
    .word 0xa85c, 0x02100008
    .word 0xa868, 0
    .word 0xa86c, 0
