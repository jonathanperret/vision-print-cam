# Loudspeaker and microphone: audio.md "Start", "Playing", "Recording".
    .include "macros.inc"
    .section .text
    .global _start
    .equ PLAY, 0x02100000
    .equ REC,  0x02110000
    .equ c10, 0xa014
    .equ c11, 0x19814
    .equ c12, 0x19833
    .equ c13, 0x19833
    .equ c14, 0x33
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    l.jal   dcache_on
    # 1 kHz square at 16 kHz: 16 samples a period, 4096 samples
    li      r10, PLAY
    l.addi  r12, r0, 0
1:  l.andi  r13, r12, 8
    l.addi  r14, r0, 8000
    l.sfeqi r13, 0
    l.bf    2f
    l.addi  r14, r0, -8000
2:  l.sh    0(r10), r14
    l.addi  r10, r10, 2
    l.addi  r12, r12, 1
    l.sfltsi r12, 4096
    l.bf    1b
    li      r3, PLAY
    l.addi  r4, r0, 8192
    l.jal   dflush
    # start
    bic     0x4800, (1 << 6) | (1 << 18)
    bic     0x8848, 0x300
    l.mfspr r31, r0, 0x884c
    li      r30, 0xf0ffffff
    l.and   r31, r31, r30
    li      r30, 0x0b000000
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x884c
    bic     0x8840, (1 << 24) | (1 << 30)
    bis     0x886c, 0x0158360f
    wr      0x8870, 0x124
    bis     0x886c, 0x0158260f
    bis     0x8870, 0x24
    bic     0x886c, 0xc0000200
    bis     0x8870, 2
    bic     0x8870, 0x200
    bis     0x8870, 1
    wr      0x8874, 0x200
    wr      0x9140, 0x10020
    li      r10, coefs
    l.addi  r12, r0, 0
3:  l.lwz   r14, 0(r10)
    l.slli  r13, r12, 18
    l.or    r13, r13, r14
    li      r31, 0x800000
    l.or    r4, r13, r31
    l.addi  r3, r0, 15
    l.jal   codec
    l.addi  r10, r10, 4
    l.addi  r12, r12, 1
    l.sfltsi r12, 27
    l.bf    3b
    .irp n, 10, 11, 12, 13, 14
    l.addi  r3, r0, \n
    li      r4, c\n
    l.jal   codec
    .endr
    l.addi  r3, r0, 2
    l.addi  r4, r0, 0x80
    l.jal   codec
    l.addi  r3, r0, 0
    l.addi  r4, r0, (6 << 4) | 1       # 16 kHz
    l.jal   codec
    l.addi  r3, r0, 3
    l.addi  r4, r0, 0
    l.jal   codec
    print   m1
    # playing
    l.addi  r3, r0, 3
    l.addi  r4, r0, 0x7000
    l.jal   codec
    l.addi  r3, r0, 4
    l.addi  r4, r0, 7
    l.jal   codec
    l.addi  r3, r0, 2
    l.addi  r4, r0, 0x10
    l.jal   codec
    bis     0x8874, 0xbb
    bic     0x8870, 0x100
    wr      0x9140, 0x202c
    wr      0x914c, 7
    wr      0x9148, PLAY
    wr      0x9144, 4096 / 2 - 1
    wr      0x9158, 4096
    wr      0x914c, 8
    l.jal   ticks
    l.ori   r14, r11, 0
4:  rd      r31, 0x9150
    l.andi  r31, r31, 4
    l.sfnei r31, 0
    l.bf    5f
    l.jal   ticks
    l.sub   r31, r11, r14
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 16000
    l.bf    4b
    print   pto
5:  l.jal   ticks
    l.sub   r4, r11, r14
    l.andi  r4, r4, 0x3fff
    li      r3, s1
    l.jal   show
    bic     0x8874, 0xff
    # recording at 16 kHz
    bis     0x886c, 0x1000
    bis     0x886c, 0x3c1f
    wr      0x9100, 0x174000
    wr      0x9104, 0x007c0002
    wr      0x9110, 0x780a0005
    wr      0x9118, 0x55500000
    wr      0x9114, 0x40000000
    wr      0x911c, 0x40003000
    wr      0x9120, 0x01007800
    wr      0x9118, 0x5553330f
    bis     0x9100, 2
    wr      0x9108, REC
    wr      0x910c, 1024 / 2 - 1
    bic     0x9100, 8
    bis     0x9100, 4
    bis     0x9100, 8
    bis     0x9114, 1 << 31
6:  rd      r31, 0x9114
    l.andi  r31, r31, 4
    l.sfeqi r31, 0
    l.bf    6b
    wr      0x9114, 0x400
    bis     0x9100, 1
    wr      0x9114, 0x30000
    l.jal   ticks
    l.ori   r14, r11, 0
7:  rd      r31, 0x9114
    l.andi  r31, r31, 1
    l.sfnei r31, 0
    l.bf    8f
    l.jal   ticks
    l.sub   r31, r11, r14
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 8000
    l.bf    7b
    print   rto
8:  l.jal   ticks
    l.sub   r4, r11, r14
    l.andi  r4, r4, 0x3fff
    li      r3, s2
    l.jal   show
    li      r3, REC
    l.addi  r4, r0, 2048
    l.jal   ddrop
    li      r10, REC
    l.lwz   r4, 0(r10)
    li      r3, s3
    l.jal   show
    l.lwz   r4, 64(r10)
    li      r3, s3
    l.jal   show
    print   done
9:  l.j     9b

codec:                               # r3 = register number, r4 = value
    l.slli  r31, r3, 24
    l.or    r31, r31, r4
    li      r30, 0x40000000
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x915c
1:  rd      r31, 0x915c
    l.sfltsi r31, 0
    l.bf    1b
    ret

    .section .words, "a"
coefs:
    .word 0x0034,0x7f98,0xc067,0x0068,0x7f2d,0xc0cf,0x00ce,0x7e54,0xc19c,0x0196,0x7c94,0xc32d,0x031a,0x78d7,0xc634,0x0603,0x704f,0xcc06
    .word 0x0a00,0x5eda,0xd3ff,0x11f1,0x3287,0xe3e2,0x19a8,0xe37a,0xf350
    str     m1, "audio: set up\n"
    str     pto, "play timeout\n"
    str     s1, "play end ticks (4096 at 16 kHz = 8389) "
    str     rto, "record timeout\n"
    str     s2, "record block full after ticks (1024 samples = 2097) "
    str     s3, "rec word "
    str     done, "audio: done\n"
