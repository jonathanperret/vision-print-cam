/* The two busy loops of the stock firmware of the Vision Print Camera 211646, copied instruction for instruction from re/stock-211646.dis so
 * that they can be timed. check_disasm.py compares the bytes of both functions in the built image with re/stock-211646-app.bin.
 *
 *   pst_stock_delay20   stock 0x020499c0..0x020499fc: the strobe/settle delay, argument * 20 loop passes
 *   pst_stock_delay_ms  stock 0x020272d8..0x02027310: delay_ms, argument * 16000 loop passes
 *   pst_stock_delay500  stock 0x02049984..0x020499bc: the motor delay, argument * 500 loop passes (printer3)
 *
 * Both keep their counter in a stack slot (l.lwz/l.sw at 0(r1)) and write below the caller's stack pointer, exactly as the stock
 * code does; they use r3 and r4 only and return with l.jr r9 (this CPU has no delay slots). Each is placed at the same address
 * modulo 64 as in the stock image (0x020499c0 = 0 mod 64, 0x020272d8 = 0x18 mod 64, 0x02049984 = 4 mod 64), so the loop sits the same way in the 16-byte
 * cache lines. Nothing here touches a register of the chip. */
    .nodelay
    .section .text.stock_loops,"ax",@progbits
    .balignl 64,0x15000000
    .global pst_stock_delay20
    .type pst_stock_delay20,@function
pst_stock_delay20:
    l.slli r4,r3,2          /* 20499c0 */
    l.slli r3,r3,4          /* 20499c4 */
    l.sw -4(r1),r1          /* 20499c8 */
    l.addi r1,r1,-8         /* 20499cc */
    l.add r3,r4,r3          /* 20499d0: 4n + 16n */
    l.sw 0(r1),r3           /* 20499d4 */
1:  l.lwz r3,0(r1)          /* 20499d8 */
    l.addi r4,r3,-1         /* 20499dc */
    l.sfnei r3,0            /* 20499e0 */
    l.sw 0(r1),r4           /* 20499e4 */
    l.bnf 2f                /* 20499e8 */
    l.nop 0                 /* 20499ec */
    l.j 1b                  /* 20499f0 */
2:  l.addi r1,r1,8          /* 20499f4 */
    l.lwz r1,-4(r1)         /* 20499f8 */
    l.jr r9                 /* 20499fc */
    .size pst_stock_delay20,.-pst_stock_delay20

    .rept 6                 /* 0x18 bytes: the next function starts at 0x18 mod 64, as stock 0x020272d8 does */
    l.nop 0
    .endr
    .global pst_stock_delay_ms
    .type pst_stock_delay_ms,@function
pst_stock_delay_ms:
    l.addi r4,r0,16000      /* 20272d8 */
    l.sw -4(r1),r1          /* 20272dc */
    l.mul r3,r3,r4          /* 20272e0 */
    l.addi r1,r1,-8         /* 20272e4 */
    l.sw 0(r1),r3           /* 20272e8 */
3:  l.lwz r3,0(r1)          /* 20272ec */
    l.addi r4,r3,-1         /* 20272f0 */
    l.sfnei r3,0            /* 20272f4 */
    l.sw 0(r1),r4           /* 20272f8 */
    l.bnf 4f                /* 20272fc */
    l.nop 0                 /* 2027300 */
    l.j 3b                  /* 2027304 */
4:  l.addi r1,r1,8          /* 2027308 */
    l.lwz r1,-4(r1)         /* 202730c */
    l.jr r9                 /* 2027310 */
    .size pst_stock_delay_ms,.-pst_stock_delay_ms

    .rept 12                /* 0x30 bytes: from 0x14 mod 64 to 0x04 mod 64, as stock 0x02049984 */
    l.nop 0
    .endr
    .global pst_stock_delay500
    .type pst_stock_delay500,@function
pst_stock_delay500:
    l.addi r4,r0,500        /* 2049984 */
    l.sw -4(r1),r1          /* 2049988 */
    l.mul r3,r3,r4          /* 204998c */
    l.addi r1,r1,-8         /* 2049990 */
    l.sw 0(r1),r3           /* 2049994 */
5:  l.lwz r3,0(r1)          /* 2049998 */
    l.addi r4,r3,-1         /* 204999c */
    l.sfnei r3,0            /* 20499a0 */
    l.sw 0(r1),r4           /* 20499a4 */
    l.bnf 6f                /* 20499a8 */
    l.nop 0                 /* 20499ac */
    l.j 5b                  /* 20499b0 */
6:  l.addi r1,r1,8          /* 20499b4 */
    l.lwz r1,-4(r1)         /* 20499b8 */
    l.jr r9                 /* 20499bc */
    .size pst_stock_delay500,.-pst_stock_delay500
    .balignl 32,0x15000000
