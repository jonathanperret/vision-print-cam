# The block at 0xd000 (copy.md, "Block at 0xd000"): packs runs of equal words.
# Source words at 0x02108000: 256 x f9f9f9f9 (1024 bytes: one run), 11223344 (plain),
# 55555555 (one equal word: copy.md says it stays), then 10 x 7e7e7e7e (40 bytes: a run).
# Expected from copy.md, in memory order (the chip is little endian): ff 03 f9 ff, 11 22 33 44, 55 x4, 27 00 7e ff (length - 1 in the first
# two bytes, little-endian: 1023 = 03ff, 39 = 0027), 4 words written.
# Destination at 0x0210c000.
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

    # the source: 268 words
    l.movhi r10, 0x0210
    l.ori   r10, r10, 0x8000
    l.movhi r11, 0xf9f9
    l.ori   r11, r11, 0xf9f9
    l.ori   r12, r0, 256
1:  l.sw    0(r10), r11
    l.addi  r10, r10, 4
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    1b
    l.nop
    l.movhi r11, 0x1122
    l.ori   r11, r11, 0x3344
    l.sw    0(r10), r11
    l.addi  r10, r10, 4
    l.movhi r11, 0x5555
    l.ori   r11, r11, 0x5555
    l.sw    0(r10), r11
    l.addi  r10, r10, 4
    l.movhi r11, 0x7e7e
    l.ori   r11, r11, 0x7e7e
    l.ori   r12, r0, 10
2:  l.sw    0(r10), r11
    l.addi  r10, r10, 4
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    2b
    l.nop
    # clean the source: 268 words = 1072 bytes = 67 lines
    l.ori   r4, r0, 66
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0210
    l.ori   r4, r4, 0x8000
    l.nop                             # MISTAKE: source not cleaned

    # the block (copy.md steps 1 to 4)
    CLRBITS 0x8844, 0x2               # gate of the block at 0xd000 (bit 1)
    SETSPR  0xd018, 0x1               # step 1: 1, then bit 4 = backwards (not set)
    SETSPR  0xd000, 0x02108000        # step 2: source
    SETSPR  0xd004, 268               #   words
    SETSPR  0xd008, 0x0210c000        #   destination
    SETSPR  0xd010, 512               #   room, in words
    SETSPR  0xd014, 3                 # step 3: acknowledge
    SETBITS 0xd018, 0x2               #   bit 1: it goes

    # step 4: wait for bit 0 or bit 1 of 0xd014 (bit 1 = failure), then bit 1 of 0xd018 clear
    l.movhi r20, 0x0010
3:  l.mfspr r3, r0, 0xd014
    l.andi  r3, r3, 0x3
    l.sfnei r3, 0
    l.bf    4f
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    3b
    l.nop
    l.movhi r7, hi(msg_stall)
    l.ori   r7, r7, lo(msg_stall)
    l.jal   uart_puts
    l.nop
    l.j     hang
    l.nop
4:  l.mfspr r5, r0, 0xd014
    l.andi  r5, r5, 0x2
    l.sfnei r5, 0
    l.bf    fail
    l.nop
    l.mfspr r3, r0, 0xd018
    l.andi  r3, r3, 0x2
    l.sfnei r3, 0
    l.bf    4b
    l.nop
    l.mfspr r21, r0, 0xd00c           # words written
    SETSPR  0xd014, 3                 # acknowledge

    # drop the destination (64 lines of 16 bytes = 1024 bytes; here 4 words used, so 1 line
    # would do; the whole 1024 is dropped to be safe), then check the four words
    l.ori   r4, r0, 63
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0210
    l.ori   r4, r4, 0xc000
    l.mtspr r0, r4, 0x1814

    l.movhi r7, hi(msg_n)
    l.ori   r7, r7, lo(msg_n)
    l.jal   uart_puts
    l.nop
    l.or    r3, r21, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    # the four words, and whether each is right
    l.movhi r10, 0x0210
    l.ori   r10, r10, 0xc000
    l.movhi r11, hi(expect)
    l.ori   r11, r11, lo(expect)
    l.ori   r12, r0, 0                # index
    l.ori   r13, r0, 0                # wrong count
5:  l.slli  r14, r12, 2
    l.add   r15, r10, r14
    l.lwz   r3, 0(r15)                # what the block wrote
    l.add   r16, r11, r14
    l.lwz   r17, 0(r16)               # what copy.md says
    l.sfeq  r3, r17
    l.bf    6f
    l.nop
    l.addi  r13, r13, 1
6:  l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_sp)
    l.ori   r7, r7, lo(msg_sp)
    l.jal   uart_puts
    l.nop
    l.addi  r12, r12, 1
    l.sfltui r12, 4
    l.bf    5b
    l.nop
    l.movhi r7, hi(msg_wrong)
    l.ori   r7, r7, lo(msg_wrong)
    l.jal   uart_puts
    l.nop
    l.or    r3, r13, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
    l.j     hang
    l.nop
fail:
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .words, "a"
expect:
    .word 0xfff903ff, 0x11223344, 0x55555555, 0xff7e0027   # little endian: memory ff 03 f9 ff, 27 00 7e ff
    .text

    .section .bytes, "a"
msg_1: .asciz "packer: source made, cleaned, block started\n"
msg_stall: .asciz "packer: block did not finish\n"
msg_fail: .asciz "packer: failure bit (1 of 0xd014) set\n"
msg_n: .asciz "packer: words written "
msg_sp: .asciz " "
msg_wrong: .asciz "packer: words wrong: "
msg_nl: .asciz "\n"
    .balign 4
