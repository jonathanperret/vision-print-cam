# Routines of the print head (docs/hardware/camera/printer.md "A line", "Heat", "A job"),
# and the thermistor (soc/adc.md "One reading"). Call with l.jal; return with l.jr r9.
# Registers: r20 the motor nibble, r26 the motor's index, r21..r25 inside head_line.
# The head routines keep the stack (r9 saved). Written for the page's sequence, not timed on a camera.

# motor_set: r20 = the four phases as a nibble: PD0 bit 3, PE10 bit 2, PA3 bit 1, PE11 bit 0.
motor_set:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    PHASE   0x800c, 0x1, 8
    PHASE   0x8010, 0x400, 4
    PHASE   0x8000, 0x8, 2
    PHASE   0x8010, 0x800, 1
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# motor_next: the next half-step of the eight-phase table (printer.md), r26 the index.
motor_next:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.movhi r5, hi(motor_tab)
    l.ori   r5, r5, lo(motor_tab)
    l.add   r5, r5, r26
    l.lbz   r20, 0(r5)
    l.addi  r26, r26, 1
    l.andi  r26, r26, 7
    l.jal   motor_set
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# head_strobe: r3 = the length in units of 1.667 us (240 cycles; 30 turns of WAIT_TURNS).
# PA9 high for that long, then low. Uses r3..r5.
head_strobe:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.or    r5, r3, r0
    SETBITS 0x8000, 0x200              # PA9 high
    l.muli  r3, r5, 30
2:  l.addi  r3, r3, -1
    l.sfnei r3, 0
    l.bf    2b
    l.nop
    CLRBITS 0x8000, 0x200              # PA9 low
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# head_line: one line of 384 dots, grey by passes (printer.md, "A line"): two half-lines,
# even dots then odd, 32 passes each, the motor's half-step at passes 0 and 16, the dots shifted
# in dot 383 first. The dot's byte is d & 255 (a ramp, not an image): a dot is heated in a pass
# when its byte is at most 8p. The strobe: base 84 units + 1 per 8 dots heated (thermistor 700 to 749
# row of the page's table). Returns r3 = 0, or 1 when PA7 says there is no paper.
head_line:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.ori   r21, r0, 0                 # half: 0 = even dots, 1 = odd
hl_half:
    l.ori   r22, r0, 0                 # pass p
hl_pass:
    l.sfeqi r22, 0
    l.bf    hl_motor
    l.nop
    l.sfeqi r22, 16
    l.bnf   hl_bits
    l.nop
hl_motor:
    l.jal   motor_next
    l.nop
    WAIT_US 840
hl_bits:
    l.ori   r24, r0, 0                 # dots heated in this pass
    l.ori   r23, r0, 383               # d, dot 383 first
hl_dot:
    l.andi  r4, r23, 1                 # a dot of this half?
    l.sfne  r4, r21
    l.bf    hl_zero
    l.nop
    l.andi  r4, r23, 0xff              # its byte
    l.slli  r5, r22, 3                 # 8p
    l.sfleu r4, r5
    l.bnf   hl_zero
    l.nop
    SETBITS 0x800c, 0x8000             # data 1: PD15 high
    l.addi  r24, r24, 1
    l.j     hl_clock
    l.nop
hl_zero:
    CLRBITS 0x800c, 0x8000             # data 0
hl_clock:
    SETBITS 0x800c, 0x2000             # PD13 high, then low
    CLRBITS 0x800c, 0x2000
    l.sfeqi r23, 0
    l.bf    hl_latch
    l.nop
    l.addi  r23, r23, -1
    l.j     hl_dot
    l.nop
hl_latch:
    CLRBITS 0x8004, 0x20               # PB5 low, then high
    SETBITS 0x8004, 0x20
    l.srli  r3, r24, 3
    l.addi  r3, r3, 84
    l.jal   head_strobe
    l.nop
    l.addi  r22, r22, 1
    l.sfltui r22, 32
    l.bf    hl_pass
    l.nop
    SETSPR  0x880c, 0x50005            # feed the watchdog after each half-line
    l.mfspr r3, r0, 0x8000             # PA7: 1 = no paper
    l.andi  r3, r3, 0x80
    l.sfnei r3, 0
    l.bf    hl_nopaper
    l.nop
    l.addi  r21, r21, 1
    l.sfltui r21, 2
    l.bf    hl_half
    l.nop
    l.ori   r3, r0, 0
    l.j     hl_out
    l.nop
hl_nopaper:
    l.ori   r3, r0, 1
hl_out:
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# adc_read_ch1: the print head's thermistor (PA6), soc/adc.md "One reading". r3 = 0..1023.
adc_read_ch1:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    CLRBITS 0x8840, 0x20000000         # the ADC's gate (bit 29): open
    SETSPR  0x9174, 71                 # 1 MHz
    SETSPR  0x9170, 0x11               # 10 + channel 1
    WAIT_US 20
    SETBITS 0x9170, 0x80               # start
    WAIT_US 20
    l.ori   r6, r0, 20000
3:  l.mfspr r3, r0, 0x9170
    l.andi  r3, r3, 0x40               # busy
    l.sfeqi r3, 0
    l.bf    4f
    l.nop
    l.addi  r6, r6, -1
    l.sfnei r6, 0
    l.bf    3b
    l.nop
4:  l.mfspr r3, r0, 0x9178
    l.andi  r3, r3, 0x3ff
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

    .section .bytes, "a"
motor_tab:                              # phases as nibbles, in the order of printer.md
    .byte 0xa, 0x2, 0x6, 0x4, 0x5, 0x1, 0x9, 0x8
    .text
