# The loudspeaker (audio.md, "Start", "Playing"): a 400 Hz square wave for 0.2 s at 16 kHz
# (codec rate 6 in register 0), 3200 samples of 16 bits, as signed halfwords (the reference
# does not say the sample format; assumed signed, first sample in the low half of a word).
# Samples at 0x02120000. Run with --wav to get what the DAC wrote.
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    RAM_START
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop
    SETBITS 0x1800, 0x1               # data cache on, so that the cleaning matters

    # the samples: 20 at +0x4000, 20 at -0x4000 (0xc000), by turns: 400 Hz at 16 kHz
    l.movhi r10, 0x0212
    l.ori   r11, r0, 0                # sample index
1:  l.ori   r12, r0, 0x4000
    l.andi  r13, r11, 0x20            # bit 5 of the index: every 32 samples. Use 20-sample halves:
    l.ori   r14, r0, 0
    l.ori   r15, r0, 0                # r15 = index mod 40
    l.ori   r15, r11, 0
2:  l.sfltui r15, 40
    l.bf    3f
    l.nop
    l.addi  r15, r15, -40
    l.j     2b
    l.nop
3:  l.sfltui r15, 20
    l.bf    4f
    l.nop
    l.ori   r12, r0, 0xc000
4:  l.slli  r16, r11, 1
    l.add   r16, r16, r10
    l.sh    0(r16), r12
    l.addi  r11, r11, 1
    l.sfltui r11, 3200
    l.bf    1b
    l.nop
    # clean the samples: 6400 bytes = 400 lines: 255 + 145
    l.ori   r4, r0, 254
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0212
    l.mtspr r0, r4, 0x180c
    l.ori   r4, r0, 144
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0212
    l.ori   r4, r4, 0x0ff0            # 0x02120000 + 255 * 16
    l.ori   r4, r4, 0x0ff0
    l.mtspr r0, r4, 0x180c
    # the start (audio.md, "Start")
    CLRBITS 0x4800, 0x00040040        # mask lines 6 and 18 (interrupts.md: bit n = line n on)
    CLRBITS 0x8848, 0x300             # clear bits 9:8
    CLRBITS 0x884c, 0x0f000000
    SETBITS 0x884c, 0x0b000000        # sound's clock divider
    CLRBITS 0x8840, 0x41000000        # gates 24 and 30 open
    SETBITS 0x886c, 0x0158360f
    SETSPR  0x8870, 0x124
    SETBITS 0x886c, 0x0158260f
    SETBITS 0x8870, 0x24
    CLRBITS 0x886c, 0xc0000200
    SETBITS 0x8870, 0x2
    CLRBITS 0x8870, 0x200
    SETBITS 0x8870, 0x1
    SETSPR  0x8874, 0x200
    SETSPR  0x9140, 0x10020
    # the codec: 15 (the filter) 27 times, then 10..14, 2, 0 and 3
    l.ori   r20, r0, 0
5:  l.movhi r4, hi(coeffs)
    l.ori   r4, r4, lo(coeffs)
    l.slli  r5, r20, 2
    l.add   r4, r4, r5
    l.lwz   r4, 0(r4)                 # coefficient i
    l.slli  r5, r20, 18
    l.or    r4, r4, r5
    l.movhi r5, 0x0080
    l.or    r4, r4, r5                # 0x800000 + i << 18 + coefficient
    l.ori   r3, r0, 15
    l.jal   codec_write
    l.nop
    l.addi  r20, r20, 1
    l.sfltui r20, 27
    l.bf    5b
    l.nop
    l.ori   r3, r0, 10
    l.ori   r4, r0, 0xa014
    l.jal   codec_write
    l.nop
    l.ori   r3, r0, 11
    l.movhi r4, 0x0001
    l.ori   r4, r4, 0x9814
    l.jal   codec_write
    l.nop
    l.ori   r3, r0, 12
    l.movhi r4, 0x0001
    l.ori   r4, r4, 0x9833
    l.jal   codec_write
    l.nop
    l.ori   r3, r0, 13
    l.movhi r4, 0x0001
    l.ori   r4, r4, 0x9833
    l.jal   codec_write
    l.nop
    l.ori   r3, r0, 14
    l.ori   r4, r0, 0x33
    l.jal   codec_write
    l.nop
    l.ori   r3, r0, 2
    l.ori   r4, r0, 0x80
    l.jal   codec_write
    l.nop
    # playing (audio.md, "Playing"): rate 6 (16 kHz) and bit 0 in register 0, volume in 3
    l.ori   r3, r0, 0
    l.ori   r4, r0, 0x61
    l.jal   codec_write
    l.nop
    l.ori   r3, r0, 3
    l.ori   r4, r0, 0x4000
    l.jal   codec_write
    l.nop
    CLRBITS 0x8874, 0xff
    SETBITS 0x8874, 0xbb              # amplifier on
    CLRBITS 0x8870, 0x100
    SETSPR  0x9140, 0x202c
    SETSPR  0x914c, 7
    SETSPR  0x9148, 0x02120000        # address
    SETSPR  0x9144, 1599              # samples / 2 - 1
    SETSPR  0x9158, 3200              # samples
    SETSPR  0x914c, 8                 # it plays
    # wait for bit 2 of 0x9150 (nothing left), at most about 0.5 s
    l.movhi r20, 0x0040
6:  l.mfspr r3, r0, 0x9150
    l.andi  r3, r3, 4
    l.sfnei r3, 0
    l.bf    7f
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    6b
    l.nop
    l.movhi r7, hi(msg_stall)
    l.ori   r7, r7, lo(msg_stall)
    l.jal   uart_puts
    l.nop
    l.j     8f
    l.nop
7:  l.movhi r7, hi(msg_done)
    l.ori   r7, r7, lo(msg_done)
    l.jal   uart_puts
    l.nop
8:  CLRBITS 0x8874, 0xff             # amplifier off
    l.mfspr r3, r0, 0x9158            # samples left (reads as the samples left)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

# codec_write: r3 = number (0..63), r4 = value (24 bits). Waits for bit 31 of 0x915c to clear,
# writes number << 24 | bit 30 | value, and waits again. Uses r5, r6.
codec_write:
1:  l.mfspr r5, r0, 0x915c
    l.srli  r5, r5, 31
    l.sfnei r5, 0
    l.bf    1b
    l.nop
    l.slli  r6, r3, 24
    l.movhi r5, 0x4000
    l.or    r6, r6, r5
    l.movhi r5, 0x00ff
    l.ori   r5, r5, 0xffff
    l.and   r4, r4, r5
    l.or    r6, r6, r4
    l.mtspr r0, r6, 0x915c
2:  l.mfspr r5, r0, 0x915c
    l.srli  r5, r5, 31
    l.sfnei r5, 0
    l.bf    2b
    l.nop
    l.jr    r9
    l.nop

    .section .words, "a"
coeffs:                               # the 27 filter coefficients, i = 0 first (audio.md)
    .word 0x0034, 0x7f98, 0xc067, 0x0068, 0x7f2d, 0xc0cf, 0x00ce, 0x7e54, 0xc19c
    .word 0x0196, 0x7c94, 0xc32d, 0x031a, 0x78d7, 0xc634, 0x0603, 0x704f, 0xcc06
    .word 0x0a00, 0x5eda, 0xd3ff, 0x11f1, 0x3287, 0xe3e2, 0x19a8, 0xe37a, 0xf350
    .text

    .section .bytes, "a"
msg_1: .asciz "sound: square wave made, starting the converter\n"
msg_stall: .asciz "sound: 0x9150 bit 2 not set\n"
msg_done: .asciz "sound: block played\n"
msg_nl: .asciz "\n"
    .balign 4
