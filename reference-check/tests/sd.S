# SD card: sd.md "Set-up", "A command", "Reading sectors". One data line.
# Reads sector 0; then writes a pattern to sector 100 and reads it back.
    .include "macros.inc"
    .section .text
    .global _start
    .equ BUF, 0x02100000
    .equ WBUF, 0x02101000
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   dcache_on
    # set-up
    bic     0x8840, 0x400000
    bis     0x9280, 0x1000
    bis     0x8344, 0x10000
    bis     0x8100, 7
    bis     0x8080, 7
    bic     0x8040, 4
    bis     0x8040, 2
    wr      0x9880, 0
    wr      0x9880, 0x42
    wr      0x9888, 255
    wr      0x9884, 0
    wr      0x9880, 0x43
    l.addi  r3, r0, 0            # CMD0, no reply
    l.addi  r4, r0, 0
    l.addi  r5, r0, 2
    l.jal   cmd
    l.addi  r3, r0, 8
    l.addi  r4, r0, 0x1aa
    l.addi  r5, r0, 1
    l.jal   cmd
    l.ori   r4, r11, 0
    li      r3, s8
    l.jal   show
    l.addi  r14, r0, 1000
1:  l.addi  r3, r0, 55
    l.addi  r4, r0, 0
    l.addi  r5, r0, 1
    l.jal   cmd
    l.addi  r3, r0, 41
    li      r4, 0x40300000       # argument: from the SD specification, not in the reference
    l.addi  r5, r0, 1
    l.jal   cmd
    l.ori   r12, r11, 0
    l.sfltsi r12, 0              # bit 31
    l.bf    2f
    l.addi  r3, r0, 5
    l.jal   delay_ms
    l.addi  r14, r14, -1
    l.sfnei r14, 0
    l.bf    1b
2:  l.ori   r4, r12, 0
    li      r3, s41
    l.jal   show
    l.addi  r3, r0, 2            # CID, long
    l.addi  r4, r0, 0
    l.addi  r5, r0, 3
    l.jal   cmd
    l.lwz   r4, 0x2000(r0)
    li      r3, scid
    l.jal   show
    l.addi  r3, r0, 3
    l.addi  r4, r0, 0
    l.addi  r5, r0, 1
    l.jal   cmd
    li      r13, 0xffff0000
    l.and   r13, r11, r13        # RCA
    l.ori   r4, r13, 0
    li      r3, s3
    l.jal   show
    l.addi  r3, r0, 9
    l.ori   r4, r13, 0
    l.addi  r5, r0, 3
    l.jal   cmd
    l.addi  r3, r0, 7
    l.ori   r4, r13, 0
    l.addi  r5, r0, 5
    l.jal   cmd
    l.addi  r3, r0, 16
    l.addi  r4, r0, 512
    l.addi  r5, r0, 1
    l.jal   cmd
    wr      0x9888, 5            # 24 MHz
    l.addi  r3, r0, 0
    l.jal   read_sector
    li      r10, BUF
    l.lwz   r4, 0x1fc(r10)
    li      r3, s0
    l.jal   show
    # write sector 100
    li      r10, WBUF
    l.addi  r12, r0, 0
3:  l.sw    0(r10), r12
    l.addi  r10, r10, 4
    l.addi  r12, r12, 4
    l.sfltsi r12, 512
    l.bf    3b
    li      r3, WBUF
    l.addi  r4, r0, 512
    l.jal   dflush
    l.addi  r3, r0, 24
    l.addi  r4, r0, 100          # sector number (card larger than 2 GB or SDHC)
    l.addi  r5, r0, 1
    l.jal   cmd
    bis     0x9880, 2            # sending: ASSUMED, the page names no start of a sending DMA
    wr      0x9890, WBUF
    wr      0x9884, 0x8000
    wr      0x9894, 512
    l.jal   wait_data
    rd      r4, 0x9880
    li      r3, sw
    l.jal   show
    l.addi  r3, r0, 100
    l.jal   read_sector
    li      r10, BUF
    l.lwz   r4, 0x1fc(r10)
    li      r3, sr
    l.jal   show
    print   done
4:  l.j     4b

cmd:                             # r3 number, r4 argument, r5 kind of reply; r11 = reply
    push
    l.addi  r3, r3, 0x40
    wrr     r3, 0x9898
    wrr     r4, 0x989c
    wr      0x9884, 0x20000
    wr      0x988c, 0x2000
    wrr     r5, 0x9884
    l.jal   ticks
    l.ori   r20, r11, 0
1:  rd      r31, 0x9880
    l.andi  r30, r31, 0          # (unused)
    li      r30, 1 << 17
    l.and   r30, r31, r30
    l.sfnei r30, 0
    l.bf    2f
    l.jal   ticks
    l.sub   r31, r11, r20
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 3300
    l.bf    1b
    li      r3, scmdto
    l.jal   puts
2:  rd      r11, 0x989c
    rd      r31, 0x9880
    li      r30, 1 << 19
    l.and   r31, r31, r30
    l.sfeqi r31, 0
    l.bf    3f
    li      r3, snoreply
    l.jal   puts
3:  wr      0x9884, 0x20000
    pop
    ret

read_sector:                     # r3 = sector, to BUF
    push
    l.addi  r1, r1, -4
    l.sw    0(r1), r3
    li      r3, BUF
    l.addi  r4, r0, 512
    l.jal   ddrop
    wr      0x9890, BUF
    wr      0x9884, 0x8000
    wr      0x9894, 512
    wr      0x9884, 0x10
    bic     0x9880, 2
    l.lwz   r4, 0(r1)
    l.addi  r1, r1, 4
    l.addi  r3, r0, 17
    l.addi  r5, r0, 1
    l.jal   cmd
    l.jal   wait_data
    li      r3, BUF
    l.addi  r4, r0, 512
    l.jal   ddrop
    pop
    ret
wait_data:
    push
    l.jal   ticks
    l.ori   r20, r11, 0
1:  rd      r31, 0x9880
    l.andi  r30, r31, 0x8000
    l.sfnei r30, 0
    l.bf    2f
    l.jal   ticks
    l.sub   r31, r11, r20
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 8000
    l.bf    1b
    li      r3, sdto
    l.jal   puts
2:  wr      0x9884, 0x8000
    pop
    ret

    str     s8, "CMD8 reply "
    str     s41, "ACMD41 reply "
    str     scid, "CID word 0 "
    str     s3, "RCA "
    str     s0, "sector 0 word 1fc (aa550000 expected) "
    str     sw, "9880 after write "
    str     sr, "sector 100 read back word 1fc (000001fc) "
    str     scmdto, "command timeout\n"
    str     snoreply, "no reply bit\n"
    str     sdto, "data timeout\n"
    str     done, "sd: done\n"
