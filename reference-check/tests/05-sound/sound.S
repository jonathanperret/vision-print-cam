# Item 5 of the reference check: sound. One second of a 1 kHz triangle wave, 16000 samples at 16 kHz,
# computed by the CPU, played through the codec with the start of soc/audio.md ("Start") and the block of
# its "Playing" section. Written from soc/audio.md, soc/programs.md (start-up), soc/cpu.md (caches).
# Started as the BootROM loader would start it: 96 MHz, PSRAM running, code at 0x02000000.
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
    .macro codec number, value             # a register of the codec = value
    li      r3, ((\number) << 24) | ((\value) & 0xffffff)
    l.jal   codec_write
    .endm
    .macro pc ch
    l.addi  r3, r0, \ch
    l.jal   uart_put
    .endm

    .section .text
    .global _start
_start:
    l.movhi r0, 0
    l.movhi r1, 0x0240
    clrb    0x0018, 6
    wr      0x880c, 0x50005
    clrb    0x8000, 0x200                   # PA9 low first
    setb    0x8380, 0x200
    clrb    0x8100, 0x200
    clrb    0x8140, 0x200
    clrb    0x8040, 0x200
    clrb    0x81c0, 0x200
    clrb    0x8200, 0x200
    clrb    0x2000, 1
    wr      0x2008, 0
    setb    0x2000, 1
    clrb    0x1800, 1
    wr      0x1808, 0x02000000
    setb    0x1800, 1
    clrb    0xa004, 0x40
    wr      0x9800, 0x721
    wr      0x9808, 0x3fff
    li      r5, 0x112a8800                  # CPU clock to 144 MHz (so the rates are the table's)
    l.addi  r6, r0, 0x1123
    l.jal   set_clock

    l.mfspr r3, r0, 0x8340                  # UART on PA7, 115200
    l.addi  r4, r0, -1024
    l.and   r3, r3, r4
    l.ori   r3, r3, 0x00c0
    l.mtspr r0, r3, 0x8340
    setb    0x8100, 0x80
    clrb    0x8040, 0x80
    wr      0x9084, 1249
    setb    0x908c, 0x30
    setb    0x9080, 0x10
    pc      'S'
    pc      'N'
    pc      'D'
    pc      ' '

    # ---- the start of soc/audio.md: lines 6 and 18 masked, clocks, pins of the codec, the filter, codec registers ----
    clrb    0x4800, 0x00040040
    clrb    0x8848, 0x300
    field   0x884c, 0x0f000000, 0x0b000000
    clrb    0x8840, 0x41000000
    setb    0x886c, 0x0158360f
    wr      0x8870, 0x124
    setb    0x886c, 0x0158260f
    setb    0x8870, 0x24
    clrb    0x886c, 0xc0000200
    setb    0x8870, 2
    clrb    0x8870, 0x200
    setb    0x8870, 1
    wr      0x8874, 0x200
    wr      0x9140, 0x10020
    la      r7, coefficients
    l.addi  r8, r0, 0
filt:
    l.lwz   r3, 0(r7)
    l.slli  r4, r8, 18
    l.or    r3, r3, r4
    li      r4, (15 << 24) | 0x800000
    l.or    r3, r3, r4
    l.jal   codec_write
    l.addi  r7, r7, 4
    l.addi  r8, r8, 1
    l.sfnei r8, 27
    l.bf    filt
    codec   10, 0xa014
    codec   11, 0x19814
    codec   12, 0x19833
    codec   13, 0x19833
    codec   14, 0x33
    codec   2, 0x80
    codec   0, 1
    codec   3, 0
    pc      'C'
    pc      'O'
    pc      'D'
    pc      ' '

    # ---- the samples: 16000 of a 1 kHz triangle at 16 kHz, amplitude 8000, 16 bits signed, low byte first ----
    li      r5, 0x02100000                  # buffer
    l.addi  r6, r0, 0                       # sample index
gen:
    l.andi  r3, r6, 15                      # phase within the period of 16 samples
    l.sfltui r3, 8
    l.bnf   gen_down
    l.muli  r3, r3, 2000                    # rising: 8 steps from -8000 to +6000
    l.addi  r3, r3, -8000
    l.j     gen_store
gen_down:
    l.addi  r3, r3, -8
    l.muli  r3, r3, -2000                   # falling: from +8000 to -6000
    l.addi  r3, r3, 8000
gen_store:
    l.sb    0(r5), r3
    l.srli  r4, r3, 8
    l.sb    1(r5), r4
    l.addi  r5, r5, 2
    l.addi  r6, r6, 1
    l.sfltui r6, 16000
    l.bf    gen
    wr      0x880c, 0x50005
    # the samples are written back from the data cache before the codec reads them (cpu.md, "A range command")
    li      r5, 0x02100000
    li      r6, 0x02100000 + 32000
wb:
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
    l.bf    wb

    # ---- "Playing": rate 16000 (code 6), volume, amplifier on, the block ----
    codec   0, 6 << 4 | 1
    codec   2, 0x10
    codec   3, 0x4000
    codec   4, 7
    codec   2, 0x10
    field   0x8874, 0xff, 0xbb              # amplifier on
    clrb    0x8870, 0x100
    wr      0x9140, 0x202c
    wr      0x914c, 7
    wr      0x9148, 0x02100000
    wr      0x9144, 16000 / 2 - 1
    wr      0x9158, 16000
    wr      0x914c, 8                       # it plays
play_wait:
    wait    1
    l.mfspr r3, r0, 0x9150
    l.andi  r3, r3, 4
    l.sfeqi r3, 0
    l.bf    play_wait
    wait    5
    field   0x8874, 0xff, 0                 # amplifier off
    pc      'D'
    pc      'O'
    pc      'N'
    pc      'E'
    pc      13
    pc      10
done:
    wr      0x880c, 0x50005
    wait    100
    l.j     done

# codec_write: r3 = number << 24 | value (leaf)
codec_write:
    l.movhi r4, 0x4000                      # bit 30: write
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x915c
cw_busy:
    l.mfspr r3, r0, 0x915c                  # until bit 31 is 0
    l.sfltsi r3, 0
    l.bf    cw_busy
    l.jr    r9

# r3 = byte, to the UART (leaf)
uart_put:
    l.mtspr r0, r3, 0x9088
ut_sent:
    l.mfspr r4, r0, 0x908c
    l.andi  r4, r4, 2
    l.sfeqi r4, 0
    l.bf    ut_sent
    l.addi  r4, r0, 1
    l.mtspr r0, r4, 0x908c
    l.jr    r9

# r3 milliseconds at 144 MHz, feeding the watchdog every millisecond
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

    .balignl 32, 0x15000000
set_clock:
    l.mtspr r0, r5, 0x885c
    l.mtspr r0, r6, 0x8858
    l.addi  r4, r0, 500
sc_wait:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    sc_wait
    l.jr    r9

coefficients:
    .word 0x0034, 0x7f98, 0xc067,  0x0068, 0x7f2d, 0xc0cf,  0x00ce, 0x7e54, 0xc19c
    .word 0x0196, 0x7c94, 0xc32d,  0x031a, 0x78d7, 0xc634,  0x0603, 0x704f, 0xcc06
    .word 0x0a00, 0x5eda, 0xd3ff,  0x11f1, 0x3287, 0xe3e2,  0x19a8, 0xe37a, 0xf350
