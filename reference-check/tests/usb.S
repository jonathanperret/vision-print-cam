# USB device, endpoint 0 only: usb.md "Start", "Endpoint 0". A vendor device with no endpoints.
    .include "macros.inc"
    .section .text
    .global _start
_start:
    li      r1, 0x023ffff0
    l.jal   init
    l.jal   clock144
    l.jal   uart_init
    l.jal   timer0_start
    bic     0x0018, 2
    bic     0x4800, 1 << 15
    bis     0x884c, 1 << 31
    bis     0x9840, 1 << 16
    l.addi  r3, r0, 1
    l.jal   delay_ms
    l.mfspr r31, r0, 0x9840
    li      r30, 0xfc0df3ff
    l.and   r31, r31, r30
    l.ori   r31, r31, 0x1080
    l.mtspr r0, r31, 0x9840
    l.addi  r3, r0, 1
    l.jal   delay_ms
    bis     0x9840, 1 << 6
    l.addi  r3, r0, 10
    l.jal   delay_ms
    bis     0x9840, 1
    l.addi  r3, r0, 1
    l.jal   delay_ms
    bis     0x9840, 4
    l.addi  r3, r0, 1
    l.jal   delay_ms
    l.mfspr r31, r0, 0x9870
    li      r30, 0x3fffffff
    l.and   r31, r31, r30
    li      r30, 0x80000000
    l.or    r31, r31, r30
    l.mtspr r0, r31, 0x9870
    bis     0x8850, 3 << 24
    bic     0x8850, 1 << 27
    bic     0x8844, 1
    bic     0xa004, 0x40
    l.addi  r3, r0, 100
    l.jal   delay_ms
    bic     0xd840, 1
    wr      0xd804, 0x1f
    l.jal   ticks
    l.ori   r14, r11, 0
1:  rd      r31, 0xd804
    l.andi  r31, r31, 8
    l.sfnei r31, 0
    l.bf    2f
    l.jal   ticks
    l.sub   r31, r11, r14
    l.andi  r31, r31, 0x3fff
    l.sfltsi r31, 8000
    l.bf    1b
    print   phyto
2:  wr      0xd800, 0xf0
    wr      0xd808, 0
    bis     0xd80c, 3 << 11
    wr      0x984c, 0x8000
    wr      0xa008 + 0x10, 1           # INTRTXE 0xa018
    wr      0xa020, 0
    wr      0xa02c, 7
    wr      0xa004, 0x60
    print   m1
    l.addi  r10, r0, 0              # address waiting to be set
    l.addi  r12, r0, 0              # requests seen
loop:
    rd      r3, 0xa028             # reading clears
    l.andi  r3, r3, 4
    l.sfeqi r3, 0
    l.bf    1f
    l.addi  r10, r0, 0
    print   rst
1:  rd      r3, 0xa008
    rd      r3, 0xa010
    wr      0xa038, 0
    rd      r14, 0xa048             # CSR0
    l.andi  r14, r14, 0xff
    l.andi  r31, r14, 0x04          # stall went out
    l.sfeqi r31, 0
    l.bf    2f
    wr      0xa048, 0
2:  l.andi  r31, r14, 0x10          # setup ended early
    l.sfeqi r31, 0
    l.bf    3f
    wr      0xa048, 0x80
3:  # pending address: next event with 1,3,4 clear, or the next request
    l.sfeqi r10, 0
    l.bf    4f
    l.andi  r31, r14, 0x1a
    l.sfnei r31, 0
    l.bf    4f
    wrr     r10, 0xa000
    l.ori   r4, r10, 0
    li      r3, sadr
    l.jal   show
    l.addi  r10, r0, 0
4:  l.andi  r31, r14, 1
    l.sfeqi r31, 0
    l.bf    loop
    rd      r31, 0xa060
    l.andi  r31, r31, 0x7f
    l.sfeqi r31, 8
    l.bnf   loop
    li      r31, 0x8000
    l.lwz   r15, 0(r31)             # type | request << 8 | value << 16
    l.lwz   r16, 4(r31)             # index | length << 16
    l.ori   r4, r15, 0
    li      r3, sreq
    l.jal   show
    l.ori   r4, r16, 0
    li      r3, sreq2
    l.jal   show
    l.andi  r13, r15, 0xffff
    li      r31, 0x0680             # get descriptor
    l.sfeq  r13, r31
    l.bf    getdesc
    l.sfeqi r13, 0x0500
    l.bf    setaddr
    l.sfeqi r13, 0x0900
    l.bf    setconf
stall:
    wr      0xa048, 0x60
    print   sst
    l.j     loop
setaddr:
    l.srli  r10, r15, 16
    wr      0xa048, 0x48
    l.j     loop
setconf:
    wr      0xa048, 0x48
    print   scf
    l.j     loop
getdesc:
    l.srli  r13, r15, 24            # type
    l.srli  r14, r15, 16
    l.andi  r14, r14, 0xff          # index
    l.sfeqi r13, 1
    l.bnf   5f
    li      r17, devd
    l.addi  r18, r0, 18
    l.j     send
5:  l.sfeqi r13, 2
    l.bnf   6f
    li      r17, cfgd
    l.addi  r18, r0, 18
    l.j     send
6:  l.sfeqi r13, 3
    l.bnf   stall
    li      r17, str0
    l.addi  r18, r0, 4
    l.sfeqi r14, 0
    l.bf    send
    li      r17, str1
    l.addi  r18, r0, 8
    l.j     send
send:                               # r17 data, r18 length; r16 >> 16 asked
    wr      0xa048, 0x40            # taken
    l.srli  r13, r16, 16
    l.sfleu r18, r13
    l.bf    7f
    l.ori   r18, r13, 0
7:  l.ori   r15, r0, 64            # packet
    l.sfgtu r18, r15
    l.bf    8f
    l.ori   r15, r18, 0
8:  rd      r31, 0xa048
    l.andi  r31, r31, 0x12
    l.sfnei r31, 0
    l.bf    8b
    l.addi  r2, r0, 0
9:  l.add   r31, r17, r2
    l.lbz   r31, 0(r31)
    wrr     r31, 0xa080
    l.addi  r2, r2, 1
    l.sfltu r2, r15
    l.bf    9b
    l.add   r17, r17, r15
    l.sub   r18, r18, r15
    l.sfeqi r18, 0
    l.bnf   10f
    wr      0xa048, 0x0a
    l.j     loop
10: wr      0xa048, 0x02
    l.j     7b

    .section .bytes, "a"
devd:   .byte 18,1, 0,2, 0xff,0,0, 64, 0x09,0x12, 0x01,0x00, 0,1, 1,2,0, 1
cfgd:   .byte 9,2, 18,0, 1,1,0, 0x80, 50,   9,4, 0,0, 0, 0xff,0,0, 0
str0:   .byte 4,3, 9,4
str1:   .byte 8,3, 'r',0,'e',0,'f',0
    str     phyto, "phy not ready\n"
    str     m1, "usb: attached\n"
    str     rst, "bus reset\n"
    str     sadr, "address set "
    str     sreq, "request "
    str     sreq2, "index, length "
    str     sst, "stalled\n"
    str     scf, "configured\n"
