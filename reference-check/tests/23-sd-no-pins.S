# Mistake: the pins (selector 7 of 0x8344, PA0 to PA2 as the block's) never set up. The rest is 20-sd-read.S: the expected result is a init or read status that is not 0.
# SD card, reading: the card's start (sd.md, "Set-up" and the command steps), then
# sector 0 into on-chip RAM at 0x3000, printed (first 16 bytes) and checked against
# the pattern of the card image (3k + 1 for byte k of sector 0). Also prints the first
# word of the CSD (CMD9's long reply, at 0x2000).
    .nodelay
    .include "vpc.inc"
    .include "sdwd-sd.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP                        # stack, interrupts off, watchdog, USB
    CLOCK_144
    UART_INIT
    l.movhi r7, hi(msg_setup)
    l.ori   r7, r7, lo(msg_setup)
    l.jal   uart_puts
    l.nop
    SDWD_SETUP pins=0                        # Mistake: the pins (selector 7 of 0x8344, PA0 to PA2 as the block's) never set up.
    l.jal   sdwd_init
    l.nop
    l.or    r11, r3, r0               # init status (0 = all answered)
    l.movhi r7, hi(msg_init)
    l.ori   r7, r7, lo(msg_init)
    l.or    r3, r11, r0
    l.jal   sdwd_show
    l.nop
    l.ori   r3, r0, 0                 # sector 0
    l.ori   r4, r0, 0x3000            # buffer
    l.jal   sdwd_read
    l.nop
    l.or    r13, r4, r0               # read status (0 = done)
    l.movhi r7, hi(msg_read)
    l.ori   r7, r7, lo(msg_read)
    l.or    r3, r13, r0
    l.jal   sdwd_show
    l.nop
    # the first 16 bytes, as four little-endian words
    l.ori   r14, r0, 0
show:
    l.ori   r4, r0, 0x3000
    l.add   r4, r4, r14
    l.lwz   r3, 0(r4)
    l.movhi r7, hi(msg_word)
    l.ori   r7, r7, lo(msg_word)
    l.jal   sdwd_show
    l.nop
    l.addi  r14, r14, 4
    l.sfltui r14, 16
    l.bf    show
    l.nop
    # the CSD's first word (long reply, 0x2000)
    l.ori   r4, r0, 0x2000
    l.lwz   r3, 0(r4)
    l.movhi r7, hi(msg_csd)
    l.ori   r7, r7, lo(msg_csd)
    l.jal   sdwd_show
    l.nop
    # all 512 bytes against the pattern
    l.ori   r12, r0, 0                # index
    l.ori   r15, r0, 0                # mismatches
cmp:
    l.ori   r16, r0, 0x3000
    l.add   r16, r16, r12
    l.lbz   r17, 0(r16)
    l.muli  r18, r12, 3
    l.addi  r18, r18, 1
    l.andi  r18, r18, 0xff
    l.sfeq  r17, r18
    l.bf    1f
    l.nop
    l.addi  r15, r15, 1
1:  l.addi  r12, r12, 1
    l.sfltui r12, 512
    l.bf    cmp
    l.nop
    l.or    r3, r15, r0
    l.movhi r7, hi(msg_mis)
    l.ori   r7, r7, lo(msg_mis)
    l.jal   sdwd_show
    l.nop
    # verdict: all three zero
    l.or    r3, r11, r13
    l.or    r3, r3, r15
    l.movhi r7, hi(msg_pass)
    l.ori   r7, r7, lo(msg_pass)
    l.sfeqi r3, 0
    l.bf    2f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
2:  l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_setup: .asciz "sd: set-up\n"
msg_init:  .asciz "init step (0 = all answered): "
msg_read:  .asciz "read status (0 = done): "
msg_word:  .asciz "word: "
msg_csd:   .asciz "CSD word 0: "
msg_mis:   .asciz "mismatched bytes (of 512): "
msg_pass:  .asciz "PASS\n"
msg_fail:  .asciz "FAIL\n"
    .balign 4
    .text
