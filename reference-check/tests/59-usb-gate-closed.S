# MISTAKE test: 55 with the USB clock gate (0x8844 bit 0) left closed.
# USB as a device (docs/hardware/soc/usb.md): start the MUSB core as the page gives it
# (Start, steps 1 to 14), then answer the host on endpoint 0 by polling INTRUSB and INTRTX
# (SET_ADDRESS, GET_DESCRIPTOR for device and configuration, SET_CONFIGURATION; the rest is refused).
# The descriptors are not in the page: they are USB 2.0 general knowledge (test IDs 1234:5678).
    .nodelay
    .include "vpc.inc"
    .include "pup-util.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP                         # stack, interrupts off, watchdog stopped, POWER bit 6 clear
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    PUTS    msg_start
    l.jal   usb_start
    l.nop
    PUTS    msg_started
    l.ori   r20, r0, 0                 # address waiting for its status stage
loop:
    l.mfspr r3, r0, 0xa028             # INTRUSB: reading clears it. bit 2 = reset
    l.andi  r3, r3, 0x4
    l.sfeqi r3, 0
    l.bf    1f
    l.nop
    PUTS    msg_reset
    l.mtspr r0, r0, 0xa000             # FADDR = 0
    l.ori   r20, r0, 0
1:  l.mfspr r3, r0, 0xa008             # INTRTX: reading clears it. bit 0 = endpoint 0
    l.andi  r3, r3, 0x1
    l.sfeqi r3, 0
    l.bf    loop
    l.nop
    l.jal   ep0
    l.nop
    l.j     loop
    l.nop

# ep0: endpoint 0's event (usb.md, "Endpoint 0"). r20 = the address to set; r23 = CSR0 read.
ep0:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    l.ori   r3, r0, 0
    l.mtspr r0, r3, 0xa038             # INDEX = 0
    l.mfspr r23, r0, 0xa048            # CSR0
    l.sfeqi r20, 0                     # a pending address goes in at the next event
    l.bf    2f
    l.nop
    PUTS    msg_faddr
    l.mtspr r0, r20, 0xa000            # FADDR
    l.ori   r20, r0, 0
2:  l.andi  r3, r23, 0x1               # bit 0: a request is there
    l.sfeqi r3, 0
    l.bf    9f
    l.nop
    # a setup request has RXCOUNT 8 (usb.md); a status packet (0 bytes) is only taken
    l.mfspr r3, r0, 0xa060
    l.andi  r3, r3, 0x7f
    l.sfeqi r3, 8
    l.bf    11f
    l.nop
    PUTS    msg_status
    l.ori   r3, r0, 0x40
    l.mtspr r0, r3, 0xa048
    l.j     9f
    l.nop
11: # the 8 setup bytes at 0x8000, one byte at a time (usb.md gives the packet as bytes, not the word order)
    l.ori   r5, r0, 0x8000
    l.lbz   r26, 1(r5)                 # bRequest
    l.lbz   r27, 3(r5)                 # wValue high: descriptor type
    l.lbz   r28, 2(r5)                 # wValue low: the address for SET_ADDRESS
    l.lbz   r29, 7(r5)                 # wLength high byte ...
    l.slli  r29, r29, 8
    l.lbz   r30, 6(r5)                 # ... and low byte
    l.or    r29, r29, r30              # wLength
    l.ori   r3, r0, 0x40               # taken: bit 6
    l.mtspr r0, r3, 0xa048
    l.sfeqi r26, 5
    l.bf    set_address
    l.nop
    l.sfeqi r26, 6
    l.bf    get_desc
    l.nop
    l.sfeqi r26, 9
    l.bf    no_data
    l.nop
refuse:                                # bits 6 and 5: refused (stall)
    PUTS    msg_refuse
    l.ori   r3, r0, 0x60
    l.mtspr r0, r3, 0xa048
    l.j     9f
    l.nop
set_address:
    PUTS    msg_setaddr
    l.or    r20, r28, r0
    l.j     no_data
    l.nop
no_data:                               # no data stage: done, data end (bit 3) with bit 6
    l.ori   r3, r0, 0x48
    l.mtspr r0, r3, 0xa048
    l.j     9f
    l.nop
get_desc:
    PUTS    msg_getdesc
    l.sfeqi r27, 1
    l.bf    3f
    l.nop
    l.sfeqi r27, 2
    l.bf    4f
    l.nop
    l.j     refuse
    l.nop
3:  l.movhi r5, hi(dev_desc)
    l.ori   r5, r5, lo(dev_desc)
    l.j     5f
    l.nop
4:  l.movhi r5, hi(cfg_desc)
    l.ori   r5, r5, lo(cfg_desc)
5:  l.ori   r6, r0, 18                 # the descriptor's length
    l.sfltu r29, r6                    # min(wLength, 18)
    l.bnf   6f
    l.nop
    l.or    r6, r29, r0
6:  l.sfeqi r6, 0
    l.bf    no_data
    l.nop
    # wait until the FIFO is free (bits 1 and 4 of CSR0 clear), then send the bytes
7:  l.mfspr r3, r0, 0xa048
    l.andi  r3, r3, 0x12
    l.sfnei r3, 0
    l.bf    7b
    l.nop
    l.movhi r7, 0
    l.ori   r7, r7, 0xa080             # the endpoint 0 FIFO
    l.ori   r8, r0, 0
8:  l.sfgeu r8, r6
    l.bf    10f
    l.nop
    l.lbz   r4, 0(r5)
    l.sb    0(r7), r4
    l.addi  r5, r5, 1
    l.addi  r8, r8, 1
    l.j     8b
    l.nop
10: l.ori   r3, r0, 0x0a               # TxPktRdy + DataEnd: the last packet
    l.mtspr r0, r3, 0xa048
    PUTS    msg_sent
    l.j     9f
    l.nop
9:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# usb_start: the order of usb.md, "Start", steps 1 to 14, with the waits given.
usb_start:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    CLRBITS 0x4800, 0x8000             # step 1
    SETBITS 0x884c, 0x80000000         # step 2
    SETBITS 0x9840, 0x10000            # step 3
    WAIT_US 1000
    l.mfspr r3, r0, 0x9840             # step 4: (old & fc0df3ff) | 1080
    l.movhi r4, hi(0xfc0df3ff)
    l.ori   r4, r4, lo(0xfc0df3ff)
    l.and   r3, r3, r4
    l.ori   r4, r0, 0x1080
    l.or    r3, r3, r4
    l.mtspr r0, r3, 0x9840
    WAIT_US 1000
    SETBITS 0x9840, 0x40               # step 5
    WAIT_US 10000
    SETBITS 0x9840, 0x1                # step 6
    WAIT_US 1000
    SETBITS 0x9840, 0x4                # step 7
    WAIT_US 1000
    CLRBITS 0x9870, 0xc0000000         # step 8: bits 31:30 = 2
    SETBITS 0x9870, 0x80000000
    SETBITS 0x8850, 0x03000000         # step 9: bits 25:24 set, bit 27 clear
    CLRBITS 0x8850, 0x08000000
    SETBITS 0x8844, 0x1                # MISTAKE: step 10's gate left closed (bit 0 set)
    CLRBITS 0xa004, 0x40
    WAIT_US 100000
    CLRBITS 0xd840, 0x1                # step 11: until bit 3 of 0xd804 (1 s at most)
    SETSPR  0xd804, 0x1f
    l.ori   r5, r0, 100
11: l.mfspr r3, r0, 0xd804
    l.andi  r3, r3, 0x8
    l.sfnei r3, 0
    l.bf    12f
    l.nop
    WAIT_US 10000
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    11b
    l.nop
12: SETSPR  0xd800, 0xf0               # step 12
    SETSPR  0xd808, 0
    SETBITS 0xd80c, 0x1800
    SETSPR  0x984c, 0x8000             # step 13
    SETSPR  0xa018, 1                  # step 14: INTRTXE (endpoint 0), INTRRXE, INTRUSBE
    SETSPR  0xa020, 0
    SETSPR  0xa02c, 7
    SETSPR  0xa004, 0x60               # POWER: connect and allow high speed
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

    .section .bytes, "a"
    .balign 4
dev_desc:                              # device descriptor, 18 bytes
    .byte 0x12, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x40
    .byte 0x34, 0x12, 0x78, 0x56, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01
cfg_desc:                              # configuration (9) and one interface (9), 18 bytes
    .byte 0x09, 0x02, 0x12, 0x00, 0x01, 0x01, 0x00, 0x80, 0x32
    .byte 0x09, 0x04, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00
msg_start:   .asciz "usb device, gate closed (mistake test)\n"
msg_started: .asciz "usb started\n"
msg_reset:   .asciz "bus reset\n"
msg_faddr:   .asciz "address set\n"
msg_setaddr: .asciz "set address\n"
msg_getdesc: .asciz "get descriptor\n"
msg_sent:    .asciz "sent\n"
msg_refuse:  .asciz "refused\n"
msg_status:  .asciz "status packet\n"
