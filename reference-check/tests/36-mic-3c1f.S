# The microphone (audio.md, "Recording"; registers 9100..9120, 9114 status): records 1024
# samples at 16 kHz into 0x02130000 (512 words, two samples a word; the reference gives
# "samples / 2 - 1" as the count), then prints what came: how many halfwords are at or
# above 0x8000 (signed negative, or offset binary upper half), min and max, first words.
# The analog stage: power.md step 10 (set bit 12 of 0x886c, then set 381f, not bit 10).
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
    # clocks: sound's divider and gates (audio.md "Start"), then the analog stage
    CLRBITS 0x8848, 0x300
    CLRBITS 0x884c, 0x0f000000
    SETBITS 0x884c, 0x0b000000
    CLRBITS 0x8840, 0x41000000
    SETBITS 0x886c, 0x1000
    SETBITS 0x886c, 0x3c1f            # MISTAKE: audio.md value, sets bit 10 (screen reset)
    # the converter's set-up (audio.md, "Recording"; registers.md 9100..9120)
    SETSPR  0x9100, 0x174000          # 16 kHz
    SETSPR  0x9104, 0x007c0002
    SETSPR  0x9110, 0x780a0005        # gain
    SETSPR  0x9118, 0x55500000
    SETSPR  0x9114, 0x40000000
    SETSPR  0x911c, 0x40003000
    SETSPR  0x9120, 0x01007800
    SETSPR  0x9118, 0x5553330f
    SETBITS 0x9100, 0x2               # bit 1
    # give the block: address, samples / 2 - 1, then clear 3, set 2, set 3
    SETSPR  0x9108, 0x02130000
    SETSPR  0x910c, 511
    CLRBITS 0x9100, 0x8
    SETBITS 0x9100, 0x4
    SETBITS 0x9100, 0x8
    SETBITS 0x9114, 0x80000000        # bit 31, then wait for bit 2 (ready)
    l.movhi r20, 0x0010
1:  l.mfspr r3, r0, 0x9114
    l.andi  r3, r3, 4
    l.sfnei r3, 0
    l.bf    2f
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    1b
    l.nop
    l.movhi r7, hi(msg_nr)
    l.ori   r7, r7, lo(msg_nr)
    l.jal   uart_puts
    l.nop
    l.j     hang
    l.nop
2:  SETSPR  0x9114, 0x400
    SETBITS 0x9100, 0x1               # bit 0: record
    SETSPR  0x9114, 0x30000
    # wait for bit 0 of 0x9114 (block full), at most about 0.5 s
    l.movhi r20, 0x0040
3:  l.mfspr r3, r0, 0x9114
    l.andi  r3, r3, 1
    l.sfnei r3, 0
    l.bf    4f
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    3b
    l.nop
    l.movhi r7, hi(msg_nf)
    l.ori   r7, r7, lo(msg_nf)
    l.jal   uart_puts
    l.nop
    l.j     hang
    l.nop
4:  l.movhi r7, hi(msg_full)
    l.ori   r7, r7, lo(msg_full)
    l.jal   uart_puts
    l.nop
    # the 512 words: count halfwords with the top bit set, min and max (unsigned 16 bit)
    l.movhi r10, 0x0213
    l.ori   r11, r0, 512
    l.ori   r12, r0, 0                # halfwords >= 0x8000
    l.ori   r13, r0, 0xffff           # min
    l.ori   r14, r0, 0                # max
    l.ori   r15, r0, 0                # zero halfwords
5:  l.lwz   r16, 0(r10)
    l.andi  r17, r16, 0xffff          # low half
    l.srli  r18, r16, 16              # high half
    l.or    r3, r17, r0
    l.jal   count_half
    l.nop
    l.or    r3, r18, r0
    l.jal   count_half
    l.nop
    l.addi  r10, r10, 4
    l.addi  r11, r11, -1
    l.sfnei r11, 0
    l.bf    5b
    l.nop
    # report: >= 0x8000 count, zero count, min, max
    l.movhi r7, hi(msg_hi)
    l.ori   r7, r7, lo(msg_hi)
    l.jal   uart_puts
    l.nop
    l.or    r3, r12, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_zero)
    l.ori   r7, r7, lo(msg_zero)
    l.jal   uart_puts
    l.nop
    l.or    r3, r15, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_min)
    l.ori   r7, r7, lo(msg_min)
    l.jal   uart_puts
    l.nop
    l.or    r3, r13, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_max)
    l.ori   r7, r7, lo(msg_max)
    l.jal   uart_puts
    l.nop
    l.or    r3, r14, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    # the first 8 words as they lie in RAM
    l.movhi r10, 0x0213
    l.ori   r11, r0, 8
6:  l.lwz   r3, 0(r10)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_sp)
    l.ori   r7, r7, lo(msg_sp)
    l.jal   uart_puts
    l.nop
    l.addi  r10, r10, 4
    l.addi  r11, r11, -1
    l.sfnei r11, 0
    l.bf    6b
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

# count_half: r3 = a halfword (low 16 bits). Updates r12 (>= 0x8000), r13 (min), r14 (max),
# r15 (zero). Uses r4. Keeps r10, r11.
count_half:
    l.andi  r3, r3, 0xffff
    l.sfeqi r3, 0
    l.bnf   1f
    l.nop
    l.addi  r15, r15, 1
1:  l.andi  r4, r3, 0x8000
    l.sfeqi r4, 0
    l.bf    2f
    l.nop
    l.addi  r12, r12, 1
2:  l.sfltu r3, r13
    l.bnf   3f
    l.nop
    l.or    r13, r3, r0
3:  l.sfgtu r3, r14
    l.bnf   4f
    l.nop
    l.or    r14, r3, r0
4:  l.jr    r9
    l.nop

    .section .bytes, "a"
msg_1: .asciz "mic: setting up, recording 1024 samples at 16 kHz\n"
msg_nr: .asciz "mic: block not ready (bit 2 of 0x9114)\n"
msg_nf: .asciz "mic: block not full in 0.5 s\n"
msg_full: .asciz "mic: block full\n"
msg_hi: .asciz "mic: halfwords >= 0x8000: "
msg_zero: .asciz " zero: "
msg_min: .asciz " min: "
msg_max: .asciz " max: "
msg_sp: .asciz " "
msg_nl: .asciz "\n"
    .balign 4
