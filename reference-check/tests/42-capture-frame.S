# The sensor input (docs/hardware/soc/capture.md): the sensor brought up as in 41-sensor-id.S,
# then the block started for a 320 x 240 NV21 picture at 0x02100000 (luma) and 0x02112c00
# (VU pairs), three frames, each read after the block's done event (bit 1 of 0xb00c).
# Flag word at 0x3800 (--ram 3800:FILE, little endian; bits in lib/sj-flags.inc):
# 0x80 no drop of the buffer's cache lines before the first frame; 0x100 clock gate 27
# closed; 0x10 PD10 not the sensor clock; 0x200 timing register 1d set to 0 and 0x400 register
# 08 (sensors.md "Traps"; the page says any of 08-29 stops the pictures).
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .include "pm.inc"
    .include "sj-flags.inc"
    .include "sj-i2c.inc"
    .include "sj-sensor.inc"
    .include "sj-report.inc"
    .include "sj-cache.inc"
    .include "sj-filters.inc"
    .include "sj-regs.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    l.movhi r24, 0
    l.ori   r24, r24, 0x3800
    l.lwz   r24, 0(r24)
    l.ori   r28, r0, 0                # failed checks
    RAM_START                         # the buffers are in the RAM chip
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop

    # the sensor: supplies, index 0, clock 16 MHz, table (41-sensor-id.S steps 1 to 6)
    l.jal   sj_supplies
    l.nop
    I2C_PINS
    l.jal   sj_index0
    l.nop
    CLRBITS 0x8868, 0x1f              # step 5: selector 0 level 0e; clock 24 MHz
    SETBITS 0x8868, 0x0e
    l.ori   r3, r0, 1
    l.jal   sj_wait_ms
    l.nop
    l.ori   r3, r0, 0x0b
    l.jal   sj_clock
    l.nop
    l.jal   sj_table_write
    l.nop
    IFNOTFLAG F_NOCLOCK, 1f
    CLRBITS 0x8348, 0xc00             # flag: PD10 not the sensor clock (selector 15 = 0)
1:  IFNOTFLAG F_TIMING, 2f
    l.ori   r3, r0, 0x42              # the trap (sensors.md): a write to a timing register
    l.ori   r4, r0, 0xfd
    l.ori   r5, r0, 0
    l.jal   i2c_write_reg
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x1d              # 1d is one of the 17 the table sets
    l.ori   r5, r0, 0
    l.jal   i2c_write_reg
    l.nop
2:  IFNOTFLAG F_TIMING08, 3f
    l.ori   r3, r0, 0x42              # register 08: the page says any of 08-29 stops them
    l.ori   r4, r0, 0xfd
    l.ori   r5, r0, 0
    l.jal   i2c_write_reg
    l.nop
    l.ori   r3, r0, 0x42
    l.ori   r4, r0, 0x08
    l.ori   r5, r0, 0
    l.jal   i2c_write_reg
    l.nop
3:

    # the picture buffer: the CPU fills it (its lines are then changed in the cache)
    l.movhi r10, 0x0210               # luma at 0x02100000 (76800 bytes), VU pairs at 0x02112c00 (38400)
    l.ori   r10, r10, 0
    l.movhi r12, 0x0211
    l.ori   r12, r12, 0xc200          # end: 0x0211c200 (115200 bytes)
    l.movhi r14, 0x8080
    l.ori   r14, r14, 0x8080
    l.or    r15, r10, r0
2:  l.sw    0(r15), r14
    l.addi  r15, r15, 4
    l.sfltu r15, r12
    l.bf    2b
    l.nop

    IFFLAG  F_NOCACHE1, 3f
    l.movhi r3, 0x0210
    l.movhi r4, 0x0001
    l.ori   r4, r4, 0xc200            # 115200 bytes
    l.ori   r5, r0, 0x1814            # write back and drop, before the block starts
    l.jal   sj_cache
    l.nop
3:

    # the block (capture.md "Start", steps 1 to 9)
    IFFLAG  F_NOGATE, 4f
    CLRBITS 0x8840, 0x08000000        # step 1: gate 27 open
    l.j     5f
    l.nop
4:  SETBITS 0x8840, 0x08000000        # flag: gate 27 closed (1 stops the block's clock)
5:  SETSPR  0xb000, 0
    SETSPR  0xb000, 0x286             # step 2: type field 2, byte order 2, polarities 1 and 1
    SETSPR  0xb01c, 0x01df027f        # step 3: 480 lines, 640 columns, less one
    SETSPR  0xb014, 0x8002f818
    SETSPR  0xb030, 0x02800000        # step 4: 640 << 16, 480 << 16
    SETSPR  0xb034, 0x01e00000
    SETBITS 0xb004, 0x00020000        # bit 17
    SETSPR  0xb180, 0x00f00140        # output 320 x 240 (h << 16, w)
    SETSPR  0xb184, 0x00040000        # (640 << 16) / (w / 2), as the page gives it
    SETSPR  0xb188, 0x00040000        # (480 << 16) / (h / 2)
    l.ori   r3, r0, 0xb18c            # the 24 filter words
    l.movhi r4, hi(sj_capfilt)
    l.ori   r4, r4, lo(sj_capfilt)
    l.ori   r5, r0, 24
    l.jal   sj_put_words
    l.nop
    SETSPR  0xb068, 320               # step 5: bytes from line to line
    SETBITS 0xb004, 0x00400000        # bit 22
    SETBITS 0xb008, 0x00080000        # step 6: bit 19 takes the settings
    CLRBITS 0xb018, 0x00020000        # bit 17 off, bit 21 on
    SETBITS 0xb018, 0x00200000
    SETSPR  0xb060, 0x02100000        # step 7: luma and VU addresses
    SETSPR  0xb064, 0x02112c00
    l.ori   r26, r0, 60               # wait for bit 19 of 0xb008 to clear: at most 60 ms
5:  l.mfspr r3, r0, 0xb008
    l.movhi r4, 0x0008
    l.and   r3, r3, r4
    l.sfeqi r3, 0
    l.bf    6f
    l.nop
    l.ori   r3, r0, 1
    l.jal   delay_ms
    l.nop
    l.addi  r26, r26, -1
    l.sfnei r26, 0
    l.bf    5b
    l.nop
6:  SETSPR  0xb00c, 0x5a              # step 8
    SETBITS 0xb014, 0x8008005a        # "set" in 0xb014 read as OR (see notes)
    SETBITS 0xb018, 0x00040000        # bit 18: the first picture
    SETBITS 0xb014, 0x80000000        # step 9: bit 31 of 0xb014 ...
    SETBITS 0xb000, 0x1               # ... and bit 0 of 0xb000: it runs

    # three pictures: wait for the scaled picture's done event (bit 1 of 0xb00c)
    l.ori   r26, r0, 0                # pictures read
7:  l.ori   r25, r0, 2000             # at most 2 s per picture
8:  l.mfspr r3, r0, 0xb00c
    l.andi  r4, r3, 2
    l.sfnei r4, 0
    l.bf    9f
    l.nop
    l.ori   r3, r0, 1
    l.jal   delay_ms
    l.nop
    l.addi  r25, r25, -1
    l.sfnei r25, 0
    l.bf    8b
    l.nop
    l.j     10f                       # no picture in time
    l.nop
9:  l.mtspr r0, r3, 0xb00c            # acknowledge: write back what was read
    l.movhi r3, 0x0210
    l.movhi r4, 0x0001
    l.ori   r4, r4, 0xc200
    l.ori   r5, r0, 0x1814            # drop the picture's lines (the CPU reads it next)
    l.jal   sj_cache
    l.nop
    l.addi  r26, r26, 1
    SETSPR  0xb060, 0x02100000        # the next picture goes to the same place
    SETSPR  0xb064, 0x02112c00
    SETBITS 0xb018, 0x00040000        # bit 18: the next one
    l.sfltui r26, 3
    l.bf    7b
    l.nop
10: CLRBITS 0xb014, 0x80000000        # stop the block before its RAM is looked at
    CLRBITS 0xb000, 0x1

    # the number of pictures, and the first word of the luma and of the VU pairs
    l.movhi r7, hi(msg_n)
    l.ori   r7, r7, lo(msg_n)
    l.ori   r3, r26, 0
    l.jal   sj_show
    l.nop
    l.sfeqi r26, 3
    l.bf    11f
    l.nop
    l.addi  r28, r28, 1
11: l.movhi r7, hi(msg_ev)
    l.ori   r7, r7, lo(msg_ev)
    l.mfspr r3, r0, 0xb00c
    l.jal   sj_show
    l.nop
    l.movhi r7, hi(msg_nd)
    l.ori   r7, r7, lo(msg_nd)
    l.movhi r3, 0x0210
    l.lwz   r3, 0(r3)
    l.jal   sj_show
    l.nop
    l.sfeqi r28, 0
    l.bf    12f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
    l.j     13f
    l.nop
12: l.movhi r7, hi(msg_pass)
    l.ori   r7, r7, lo(msg_pass)
13: l.jal   uart_puts
    l.nop
14: l.j     14b
    l.nop

    .section .bytes, "a"
msg_1:    .asciz "sensor input: 320 x 240 NV21, three pictures\n"
msg_n:    .asciz "pictures done (want 3): "
msg_ev:   .asciz "0xb00c events: "
msg_nd:   .asciz "first luma word at 0x02100000: "
msg_pass: .asciz "PASS\n"
msg_fail: .asciz "FAIL\n"
    .include "sj-table.inc"
    .text
