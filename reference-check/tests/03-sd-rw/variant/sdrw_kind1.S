# Item 3 of the reference check: 4096 bytes (eight sectors) written to the memory card and read back.
# Raw sectors 1000..1007, not a file system (the reference has no file-system page). Written from
# soc/sd.md ("Set-up", "A command", "Reading sectors", "Writing sectors") and soc/uart.md.
# Result on the UART: "SD mismatches=... errors=...". Started as the BootROM loader would start it.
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
    .macro cmd number, kind                 # argument in r4; the reply comes back in r3
    l.addi  r3, r0, \number + 0x40
    l.addi  r5, r0, \kind
    l.jal   sd_command
    .endm
    .macro pc ch                            # one character to the UART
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
    li      r5, 0x112a8800                  # CPU clock to 144 MHz
    l.addi  r6, r0, 0x1123
    l.jal   set_clock

    # ---- UART: PA7 out, 115200 (soc/programs.md, "A first program") ----
    l.mfspr r3, r0, 0x8340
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
    pc      'D'
    pc      ' '

    # ---- the card: soc/sd.md, "Set-up" and "Example" ----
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
    wr      0x9888, 239                     # identify at 600 kHz
    wr      0x9884, 0
    setb    0x9880, 1

    l.addi  r4, r0, 0
    cmd     0, 2
    l.addi  r4, r0, 0x1aa
    cmd     8, 1
1:  l.addi  r4, r0, 0
    cmd     55, 1
    li      r4, 0x40ff8000
    cmd     41, 1
    l.sfgesi r3, 0
    l.bf    1b
    l.addi  r4, r0, 0
    cmd     2, 3
    l.addi  r4, r0, 0
    cmd     3, 1
    li      r4, 0xffff0000
    l.and   r4, r3, r4                      # the card's address, bits 31:16
    l.sw    0x3f08(r0), r4                  # kept on chip: the routines below read it
    cmd     9, 3
    l.lwz   r4, 0x3f08(r0)
    cmd     7, 5
    l.addi  r4, r0, 512
    cmd     16, 1
    wr      0x9888, 5                       # 24 MHz at 144 MHz
    pc      'C'
    pc      'K'
    pc      ' '

    # ---- the buffer A: the pattern, written by the CPU through the data cache ----
    li      r14, 0                          # byte index
    li      r15, 0x02110000
fillA:
    l.muli  r3, r14, 37
    l.addi  r3, r3, 11
    l.sb    0(r15), r3
    l.addi  r15, r15, 1
    l.addi  r14, r14, 1
    l.sfltui r14, 4096
    l.bf    fillA
    wr      0x880c, 0x50005

    # ---- write eight sectors (sector 1000 + k from buffer A + 512 k) ----
    l.addi  r14, r0, 0
wloop:
    l.addi  r6, r14, 0
    l.addi  r6, r6, 1000
    l.slli  r7, r14, 9
    li      r4, 0x02110000
    l.add   r7, r7, r4
    l.jal   sd_write
    l.add   r18, r18, r8                    # errors
    l.addi  r14, r14, 1
    l.sfltui r14, 8
    l.bf    wloop
    pc      'W'
    pc      ' '

    # ---- buffer B cleared, then eight sectors read into it ----
    li      r15, 0x02120000
    li      r16, 0x02120000 + 4096
clrB:
    l.sw    0(r15), r0
    l.addi  r15, r15, 4
    l.sfltu r15, r16
    l.bf    clrB
    l.addi  r14, r0, 0
rloop:
    l.addi  r6, r14, 0
    l.addi  r6, r6, 1000
    l.slli  r7, r14, 9
    li      r4, 0x02120000
    l.add   r7, r7, r4
    l.jal   sd_read
    l.add   r18, r18, r8
    l.addi  r14, r14, 1
    l.sfltui r14, 8
    l.bf    rloop
    pc      'R'
    pc      ' '

    # ---- compare A and B byte by byte: r19 mismatches ----
    li      r14, 0
    l.addi  r19, r0, 0
    li      r15, 0x02110000
    li      r16, 0x02120000
cmp:
    l.lbz   r3, 0(r15)
    l.lbz   r4, 0(r16)
    l.sfeq  r3, r4
    l.bf    same
    l.addi  r19, r19, 1
same:
    l.addi  r15, r15, 1
    l.addi  r16, r16, 1
    l.addi  r14, r14, 1
    l.sfltui r14, 4096
    l.bf    cmp
    wr      0x880c, 0x50005

    pc      'm'
    pc      '='
    l.or    r3, r19, r0
    l.jal   puthex
    pc      ' '
    pc      'e'
    pc      '='
    l.or    r3, r18, r0
    l.jal   puthex
    pc      13
    pc      10

done:
    wr      0x880c, 0x50005
    wait    100
    l.j     done

# ---- routines: r9 is saved where they call another one ----

# r3 = byte, to the UART (leaf). Clobbers r4.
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

# r3 = a value; eight hex digits. Saves r9 in r24.
puthex:
    l.or    r24, r9, r0
    l.or    r27, r3, r0
    l.addi  r26, r0, 28
ph_next:
    l.srl   r3, r27, r26
    l.andi  r3, r3, 15
    l.sfltui r3, 10
    l.bf    ph_low
    l.addi  r3, r3, 87                      # a to f
    l.j     ph_dig
ph_low:
    l.addi  r3, r3, 48                      # 0 to 9
ph_dig:
    l.jal   uart_put
    l.addi  r26, r26, -4
    l.sfgesi r26, 0
    l.bf    ph_next
    l.jr    r24

# sd_command: r3 = number + 0x40, r4 = argument, r5 = kind of reply; reply in r3 (leaf except for the wait)
sd_command:
    l.mtspr r0, r3, 0x9898
    l.mtspr r0, r4, 0x989c
    l.movhi r3, 2                           # acknowledge bit 17
    l.mtspr r0, r3, 0x9884
    l.addi  r3, r0, 0x2000
    l.mtspr r0, r3, 0x988c
    l.mtspr r0, r5, 0x9884                  # it goes
sc_wait:
    l.mfspr r3, r0, 0x9880
    l.srli  r3, r3, 17
    l.andi  r3, r3, 5
    l.sfeqi r3, 0
    l.bf    sc_wait
    l.mfspr r3, r0, 0x989c
    l.movhi r4, 2
    l.mtspr r0, r4, 0x9884
    l.jr    r9

# sd_write: r6 = sector, r7 = buffer (512 bytes, 16-aligned). r8 = 0 or 1 (error). Preserves r6, r7.
sd_write:
    l.or    r25, r9, r0
    l.addi  r3, r0, 31
    l.mtspr r0, r3, 0x181c
    l.mtspr r0, r7, 0x180c                  # buffer's lines written back: the card reads the RAM
    l.addi  r3, r0, 24 + 0x40
    l.or    r4, r6, r0
    l.addi  r5, r0, 1
    l.jal   sd_command                      # 1: the command first; then the data
    l.mfspr r3, r0, 0x9880
    l.addi  r4, r0, -3                      # clear bit 1
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x9880
    l.mtspr r0, r7, 0x9890
    l.addi  r3, r0, 0x8000                  # acknowledge bit 15
    l.mtspr r0, r3, 0x9884
    l.addi  r3, r0, 512
    l.mtspr r0, r3, 0x9894
    l.addi  r3, r0, 0x30                    # bits 4 and 5: the sector goes
    l.mtspr r0, r3, 0x9884
sw_done:
    l.mfspr r3, r0, 0x9880
    l.andi  r3, r3, 0x8000
    l.sfeqi r3, 0
    l.bf    sw_done
    l.addi  r3, r0, 0x8000
    l.mtspr r0, r3, 0x9884                  # acknowledge
    l.mfspr r3, r0, 0x9880
    li      r4, 0x600000
    l.and   r3, r3, r4
    li      r4, 0x400000                    # bits 22:21 = 2: the card took the sector
    l.sfeq  r3, r4
    l.bf    sw_took
    l.addi  r8, r0, 1
    l.j     sw_end
sw_took:
    l.addi  r8, r0, 0
sw_end:
    l.mfspr r3, r0, 0x9880                  # step 6: wait until the card has programmed
    l.ori   r3, r3, 2
    l.mtspr r0, r3, 0x9880
sw_prog:
    l.mfspr r3, r0, 0x9880
    li      r4, 0x100000
    l.and   r3, r3, r4
    l.sfeqi r3, 0
    l.bf    sw_prog
    l.mfspr r3, r0, 0x9880
    l.addi  r4, r0, -3
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x9880
sw_status:
    l.addi  r3, r0, 13 + 0x40               # command 13 with the card's address until tran state
    l.lwz   r4, 0x3f08(r0)
    l.addi  r5, r0, 1
    l.jal   sd_command
    l.andi  r3, r3, 0x1e00
    l.sfnei r3, 0x800
    l.bf    sw_status
    l.jr    r25

# sd_read: r6 = sector, r7 = buffer. r8 = 0 or 1. Preserves r6, r7.
sd_read:
    l.or    r25, r9, r0
    l.addi  r3, r0, 31                      # invalidate the buffer's lines before the card writes
    l.mtspr r0, r3, 0x181c
    l.mtspr r0, r7, 0x1814
    l.mtspr r0, r7, 0x9890
    l.addi  r3, r0, 0x8000
    l.mtspr r0, r3, 0x9884
    l.addi  r3, r0, 512
    l.mtspr r0, r3, 0x9894
    l.mfspr r3, r0, 0x9880                  # clear bit 1
    l.addi  r4, r0, -3
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x9880
    l.addi  r3, r0, 17 + 0x40
    l.or    r4, r6, r0
    l.addi  r5, r0, 1                       # VARIANT: the kind alone, as the reference example writes it
    l.jal   sd_command
sr_done:
    l.mfspr r3, r0, 0x9880
    l.andi  r3, r3, 0x8000
    l.sfeqi r3, 0
    l.bf    sr_done
    l.addi  r3, r0, 0x8000
    l.mtspr r0, r3, 0x9884
    l.mfspr r3, r0, 0x9880
    li      r4, 0x10000
    l.and   r3, r3, r4
    l.sfeqi r3, 0
    l.bf    sr_ok
    l.addi  r8, r0, 1                       # bit 16: data error
    l.j     sr_end
sr_ok:
    l.addi  r8, r0, 0
sr_end:
    l.addi  r3, r0, 31                      # invalidated again before the CPU looks
    l.mtspr r0, r3, 0x181c
    l.mtspr r0, r7, 0x1814
    l.jr    r25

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
sc2:
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    sc2
    l.jr    r9
