# Drawing in NV21, 320 x 240, at 0x02100000 (Y) and 0x02112c00 (VU). display.md "Main picture".
    .include "macros.inc"
    .section .text
    .global bars, fill_rect, big_text
    .equ Y, 0x02100000
    .equ C, 0x02112c00

# fill_rect(r3 x, r4 y, r5 w, r6 h, r7 = Y | V<<8 | U<<16), even numbers
fill_rect:
    l.addi  r20, r0, 0              # line
1:  l.sfges r20, r6
    l.bf    4f
    l.add   r21, r4, r20
    l.muli  r22, r21, 320
    l.add   r22, r22, r3
    li      r23, Y
    l.add   r22, r22, r23
    l.addi  r24, r0, 0
2:  l.sb    0(r22), r7
    l.addi  r22, r22, 1
    l.addi  r24, r24, 1
    l.sflts r24, r5
    l.bf    2b
    l.andi  r25, r20, 1
    l.sfnei r25, 0
    l.bf    5f
    l.srli  r22, r21, 1
    l.muli  r22, r22, 320
    l.add   r22, r22, r3
    li      r23, C
    l.add   r22, r22, r23
    l.addi  r24, r0, 0
    l.srli  r25, r7, 8
    l.srli  r26, r7, 16
3:  l.sb    0(r22), r25             # V first
    l.sb    1(r22), r26
    l.addi  r22, r22, 2
    l.addi  r24, r24, 2
    l.sflts r24, r5
    l.bf    3b
5:  l.addi  r20, r20, 1
    l.j     1b
4:  ret

bars:                               # eight bars: white yellow cyan green magenta red blue black
    push
    l.addi  r12, r0, 0
1:  l.muli  r3, r12, 40
    l.addi  r4, r0, 0
    l.addi  r5, r0, 40
    l.addi  r6, r0, 240
    l.slli  r7, r12, 2
    li      r8, colours
    l.add   r7, r7, r8
    l.lwz   r7, 0(r7)
    l.jal   fill_rect
    l.addi  r12, r12, 1
    l.sfltsi r12, 8
    l.bf    1b
    pop
    ret

# big_text(r3 x, r4 y, r5 glyphs, r6 count): 5 x 7 glyphs, one byte a row, bit 4 left, 6 times; white
big_text:
    push
    l.ori   r12, r3, 0
    l.ori   r13, r4, 0
    l.ori   r14, r5, 0
    l.ori   r15, r6, 0
1:  l.addi  r16, r0, 0              # row
2:  l.add   r17, r14, r16
    l.lbz   r17, 0(r17)
    l.addi  r18, r0, 0              # column
3:  l.addi  r8, r0, 4
    l.sub   r8, r8, r18
    l.srl   r8, r17, r8
    l.andi  r8, r8, 1
    l.sfeqi r8, 0
    l.bf    4f
    l.muli  r3, r18, 6
    l.add   r3, r3, r12
    l.muli  r4, r16, 6
    l.add   r4, r4, r13
    l.addi  r5, r0, 6
    l.addi  r6, r0, 6
    li      r7, 0x008080ff
    l.jal   fill_rect
4:  l.addi  r18, r18, 1
    l.sfltsi r18, 5
    l.bf    3b
    l.addi  r16, r16, 1
    l.sfltsi r16, 7
    l.bf    2b
    l.addi  r14, r14, 7
    l.addi  r12, r12, 36
    l.addi  r15, r15, -1
    l.sfgtsi r15, 0
    l.bf    1b
    pop
    ret

    .section .words, "a"
colours:  # Y | V<<8 | U<<16, full-range BT.601
    .word 0x008080ff, 0x000095e2, 0x00ab01b3, 0x002c1596, 0x00d4eb69, 0x0055ff4c, 0x00ff6b1d, 0x00808000
