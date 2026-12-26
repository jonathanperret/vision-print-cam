# Start the RAM chip at 0x02000000, as docs/hardware/soc/ram.md gives it, in
# the order and with the values it lists (the cameras as sold write them).
# Runs from on-chip RAM. Uses r3..r7, r11 (the controller loop's scratch).
# On return: the chip answers at 0x02000000; SPR 0xf844 and 0xf848 hold what
# the chip says of itself (ram.md, step 5), for the caller to judge.
.macro RAM_START
    # before it: clocks (ram.md "Before it: clocks")
    # 1: 0x8868 bits 14:13 = 2, wait 20 turns
    CLRBITS 0x8868, 0x6000
    SETBITS 0x8868, 0x4000
    WAIT_TURNS 20
    # 2: 0x8868 bits 27:23 = 8, then bit 22, wait 500 turns
    CLRBITS 0x8868, 0x0f800000
    SETBITS 0x8868, 0x04000000
    SETBITS 0x8868, 0x00400000
    WAIT_TURNS 500
    # 3: the watchdog, stopped
    SETSPR  0x880c, 0x5500
    # 4: timer 0 counts the 32768 Hz oscillator (bit 24 of 0x8848), wait above 16
    SETBITS 0x8848, 0x01000000
    SETSPR  0x9800, 0x700
    SETSPR  0x9808, 0x3fff
    SETSPR  0x9804, 0
    SETBITS 0x9800, 0x1
1:  l.mfspr r3, r0, 0x9804
    l.andi  r3, r3, 0x3fff
    l.sfleui r3, 16
    l.bf    1b
    l.nop
    # 5: PLL1 = 144 MHz
    SETSPR  0x885c, 0x112a8800
    SETSPR  0x8858, 0x1123
    # 6: PLL2
    SETSPR  0x8864, 0x0bebc200
    SETSPR  0x8860, 0x1623
    # 7: low byte of 0x884c = 1; bits 1:0 of 0x8848; wait 500 turns
    CLRBITS 0x884c, 0xff
    SETBITS 0x884c, 0x1
    SETBITS 0x8848, 0x3
    WAIT_TURNS 500

    # the pins: the end values of the bit-by-bit loop of ram.md
    SETSPR  0x8288, 0x07ffdfff
    SETSPR  0x8280, 0x07ffc000

    # the controller (ram.md, "The controller")
    # 1: clear bit 0 of 0x8884, wait 100, set it, wait 1000
    CLRBITS 0x8884, 0x1
    WAIT_TURNS 100
    SETBITS 0x8884, 0x1
    WAIT_TURNS 1000
    # 2: read 0xf818 until none of bits 15, 23, 31 is set; add 1 to the 3-bit field below
    #    each set bit (15: 10:8, 23: 18:16, 31: 26:24) and write back
3:  l.mfspr r5, r0, 0xf818
    l.movhi r6, 0x8080
    l.ori   r6, r6, 0x8000            # bits 31, 23, 15
    l.and   r7, r5, r6
    l.sfeqi r7, 0
    l.bf    4f
    l.nop
    l.movhi r8, 0x0000
    l.ori   r8, r8, 0x8000            # bit 15 set?
    l.and   r11, r5, r8
    l.sfeqi r11, 0
    l.bf    5f
    l.nop
    l.ori   r8, r0, 0x0100
    l.add   r5, r5, r8                # field 10:8 + 1
5:  l.movhi r8, 0x0080                # bit 23 set?
    l.and   r11, r5, r8
    l.sfeqi r11, 0
    l.bf    6f
    l.nop
    l.movhi r8, 0x0001
    l.add   r5, r5, r8                # field 18:16 + 1
6:  l.movhi r8, 0x8000                # bit 31 set?
    l.and   r11, r5, r8
    l.sfeqi r11, 0
    l.bf    7f
    l.nop
    l.movhi r8, 0x0100
    l.add   r5, r5, r8                # field 26:24 + 1
7:  l.mtspr r0, r5, 0xf818
    l.j     3b
    l.nop
4:  WAIT_TURNS 10000                  # none set: wait, and look once more
    l.mfspr r5, r0, 0xf818
    l.movhi r6, 0x8080
    l.ori   r6, r6, 0x8000
    l.and   r7, r5, r6
    l.sfnei r7, 0
    l.bf    3b
    l.nop
    # 3: the table, in its order: left column, then right column; f800 last
    SETSPR  0xf804, 0x80000001
    SETSPR  0xf828, 0x0140752b
    SETSPR  0xf82c, 0x00000191
    SETSPR  0xf830, 0x0000024b
    SETSPR  0xf834, 0x00030d40
    SETSPR  0xf838, 0x000186a0
    SETSPR  0xf868, 0x00007536
    SETSPR  0xf86c, 0x00000010
    SETSPR  0xf870, 0x00007534
    SETSPR  0xf874, 0x000186a6
    SETSPR  0xf878, 0x00000010
    SETSPR  0xf87c, 0x00007534
    SETSPR  0xf858, 0x0008000b
    SETSPR  0xf85c, 0x0103000c
    SETSPR  0xf864, 0x80030d40
    SETSPR  0xf83c, 0x00008019
    SETSPR  0xf810, 0x000f0003
    SETSPR  0xf884, 0x0000408a
    SETSPR  0xf880, 0x01070007
    SETSPR  0xf8a4, 0x00000000
    SETSPR  0xf890, 0x000000c9
    SETSPR  0xf894, 0x00000005
    SETSPR  0xf800, 0x00000001        # last: it starts
    # 4: wait until 0xf860 reads 3
8:  l.mfspr r3, r0, 0xf860
    l.sfnei r3, 3
    l.bf    8b
    l.nop
    # 6: clear bits 14:13 of 0xf8ac
    CLRBITS 0xf8ac, 0x6000
.endm
