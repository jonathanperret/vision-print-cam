# SPI flash: spi-flash.md "Set-up", "One command"; flash.md "Commands". Reads; then (EMULATOR ONLY,
# with --allow-flash-writes) erases and programs one sector at 0x1f0000.
    .include "macros.inc"
    .section .text
    .global _start
    .equ BUF, 0x02100000
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   dcache_on
    l.jal   flash_setup
    l.jal   sel
    l.addi  r3, r0, 0x9f
    l.jal   send
    l.addi  r12, r0, 0
    .irp i, 0, 1, 2
    l.jal   recv
    l.slli  r12, r12, 8
    l.or    r12, r12, r11
    .endr
    l.jal   desel
    l.ori   r4, r12, 0
    li      r3, s1
    l.jal   show
    # read 16 bytes of sector 0, byte by byte
    l.jal   sel
    l.addi  r3, r0, 3
    l.jal   send
    .irp i, 0, 1, 2
    l.addi  r3, r0, 0
    l.jal   send
    .endr
    print   s2
    l.addi  r10, r0, 8
1:  l.jal   recv
    l.ori   r3, r11, 0
    l.jal   puthex
    l.addi  r10, r10, -1
    l.sfnei r10, 0
    l.bf    1b
    l.jal   desel
    l.jal   nl
    # same by DMA, 512 bytes
    l.addi  r3, r0, 0
    l.jal   dma_read
    li      r10, BUF
    l.lwz   r4, 4(r10)
    li      r3, s3
    l.jal   show
    # erase and program at 0x1f0000
    print   s4
    l.jal   wren
    l.jal   sel
    l.addi  r3, r0, 0x05
    l.jal   send
    l.jal   recv
    l.ori   r10, r11, 0
    l.jal   desel
    l.ori   r4, r10, 0
    li      r3, s5
    l.jal   show
    l.jal   sel
    l.addi  r3, r0, 0x20
    l.jal   send
    l.addi  r3, r0, 0x1f
    l.jal   send
    l.addi  r3, r0, 0
    l.jal   send
    l.addi  r3, r0, 0
    l.jal   send
    l.jal   desel
    l.jal   wait_busy
    l.jal   wren
    l.jal   sel
    l.addi  r3, r0, 0x02
    l.jal   send
    l.addi  r3, r0, 0x1f
    l.jal   send
    l.addi  r3, r0, 0
    l.jal   send
    l.addi  r3, r0, 0
    l.jal   send
    l.addi  r10, r0, 0
2:  l.ori   r3, r10, 0x40
    l.jal   send
    l.addi  r10, r10, 1
    l.sfltsi r10, 8
    l.bf    2b
    l.jal   desel
    l.jal   wait_busy
    li      r3, 0x1f0000
    l.jal   dma_read
    li      r10, BUF
    l.lwz   r4, 0(r10)
    li      r3, s6
    l.jal   show
    l.lwz   r4, 8(r10)
    li      r3, s7
    l.jal   show
    print   done
3:  l.j     3b

flash_setup:
    l.mfspr r31, r0, 0x8850
    li      r30, 0x0fffffff
    l.and   r31, r31, r30
    li      r30, 0x30000000
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x8850
    bic     0x8844, 8
    bic     0x8840, 0x100000
    l.mfspr r31, r0, 0x8344
    li      r30, ~(3 << 20)
    l.and   r31, r31, r30
    li      r30, 1 << 20
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x8344
    bis     0x8100, 0xd00
    bis     0x8000, 0x400
    bic     0x8040, 0xd00
    wr      0x9000, 0x01115005
    wr      0x9004, 0
    wr      0x9008, 0
    wr      0x900c, 0
    wr      0x9244, 0x03ff0000
    wr      0x9248, 0
    wr      0x924c, 5
    wr      0x9250, 0
    wr      0x9254, 0
    wr      0x9258, 0
    wr      0x925c, 0
    wr      0x9260, 0xffff
    wr      0x9264, 0xffffffff
    wr      0x9268, 0
    wr      0x926c, 0x0fffffff
    wr      0x9270, 0x0fffffff
    wr      0x9274, 0
    wr      0x9278, 0
    wr      0x927c, 0
    ret
sel:    bic 0x9000, 0x4000
    ret
desel:  bis 0x9000, 0x4000
    ret
send:                                   # r3 = byte
    bic     0x9000, 0x80
    wrr     r3, 0x9250
    wr      0x9244, 1
1:  rd      r31, 0x9248
    l.andi  r31, r31, 1
    l.sfeqi r31, 0
    l.bf    1b
    ret
recv:                                   # r11 = byte
    bis     0x9000, 0x80
    wr      0x9250, 0xff
    wr      0x9244, 1
1:  rd      r31, 0x9248
    l.andi  r31, r31, 1
    l.sfeqi r31, 0
    l.bf    1b
    rd      r11, 0x9250
    l.andi  r11, r11, 0xff
    ret
wren:
    push
    l.jal   sel
    l.addi  r3, r0, 6
    l.jal   send
    l.jal   desel
    pop
    ret
wait_busy:
    push
1:  l.jal   sel
    l.addi  r3, r0, 5
    l.jal   send
    l.jal   recv
    l.ori   r17, r11, 0
    l.jal   desel
    l.andi  r17, r17, 1
    l.sfnei r17, 0
    l.bf    1b
    pop
    ret
dma_read:                               # r3 = flash address: 512 bytes to BUF
    push
    l.ori   r18, r3, 0
    li      r3, BUF
    l.addi  r4, r0, 512
    l.jal   ddrop
    l.jal   sel
    l.addi  r3, r0, 3
    l.jal   send
    l.srli  r3, r18, 16
    l.andi  r3, r3, 0xff
    l.jal   send
    l.srli  r3, r18, 8
    l.andi  r3, r3, 0xff
    l.jal   send
    l.andi  r3, r18, 0xff
    l.jal   send
    bis     0x9000, 2
    wr      0x900c, 0x85
    wr      0x9254, 512 / 4 - 1
    wr      0x9258, BUF
    wr      0x925c, 0x06000000
    wr      0x9244, 0x20000
    wr      0x9244, 2
1:  rd      r31, 0x9248
    l.andi  r31, r31, 2
    l.sfeqi r31, 0
    l.bf    1b
    bic     0x9000, 2
    bic     0x900c, 0xc00ff
    li      r3, BUF
    l.addi  r4, r0, 512
    l.jal   ddrop
    l.jal   desel
    pop
    ret

    str     s1, "JEDEC id "
    str     s2, "sector 0, first 8 bytes: "
    str     s3, "DMA read, word at 4 (BLDR = 52444c42) "
    str     s4, "erase and program 0x1f0000\n"
    str     s5, "status after 06 "
    str     s6, "read back word 0 (43424140) "
    str     s7, "word 8, erased "
    str     done, "flash: done\n"
