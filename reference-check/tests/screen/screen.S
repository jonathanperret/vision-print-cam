# Item 1 of the reference check: draw a picture on the panel, from the reference alone.
# Steps: stack, interrupts off, feed watchdog; fill an NV21 picture in PSRAM (three bands);
# panel: order 0x36 = a0, window 0x2a/0x2b, then "write memory" 0x2c; compositor frame as in
# soc/display.md "From picture to panel" with w=320, h=240; then wait for completion.
    .nodelay
    .macro LI r, v
    l.movhi \r, hi(\v)
    l.ori   \r, \r, lo(\v)
    .endm
    .macro SET spr, v
    LI      r4, \v
    l.mtspr r0, r4, \spr
    .endm

    .section .text
    .global _start
_start:
    l.movhi r0, 0
    LI      r1, 0x02400000
    l.mfspr r3, r0, 0x0018        # interrupts off: clear bits 1 and 2
    l.addi  r4, r0, -7
    l.and   r3, r3, r4
    l.mtspr r0, r3, 0x0018
    l.jal   feed

    # picture: luma 320x240 at L, chroma 320x120 (NV21: V,U pairs) at C
    LI      r3, 0x02100000        # luma band 1 (rows 0-79): dark
    LI      r4, 6400
    LI      r5, 0x20202020
    l.jal   fill
    LI      r3, 0x02106400        # luma band 2 (rows 80-159): mid
    LI      r4, 6400
    LI      r5, 0x90909090
    l.jal   fill
    LI      r3, 0x0210c800        # luma band 3 (rows 160-239): bright
    LI      r4, 6400
    LI      r5, 0xd0d0d0d0
    l.jal   fill
    LI      r3, 0x02120000        # chroma band 1: grey
    LI      r4, 3200
    LI      r5, 0x80808080
    l.jal   fill
    LI      r3, 0x02123200        # chroma band 2: V=ff U=00 (red-ish)
    LI      r4, 3200
    LI      r5, 0x00ff00ff
    l.jal   fill
    LI      r3, 0x02126400        # chroma band 3: V=00 U=ff (blue-ish)
    LI      r4, 3200
    LI      r5, 0xff00ff00
    l.jal   fill

    # the panel: out of sleep (0x11, 200 ms), 3a = 55 (RGB565), 20 (not inverted), on (0x29, 10 ms)
    l.jal   feed
    # camera/screen.md Set-up step 1-2: clock gates, pin mux, pins (banks C and E: +8 and +0x10 from bank A)
    l.mfspr r5, r0, 0x8840
    LI      r6, 0xfdffff7f
    l.and   r5, r5, r6
    l.mtspr r0, r5, 0x8840
    l.mfspr r5, r0, 0x8348
    LI      r6, 0xfffffc3f
    l.and   r5, r5, r6
    l.mtspr r0, r5, 0x8348
    l.mfspr r5, r0, 0x8348
    LI      r6, 0x340
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8348
    l.mfspr r5, r0, 0x8388
    LI      r6, 0x1fe0
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8388
    l.mfspr r5, r0, 0x8048
    LI      r6, 0x1fe0
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8048
    l.mfspr r5, r0, 0x8108
    LI      r6, 0x1fe0
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8108
    l.mfspr r5, r0, 0x8390
    LI      r6, 0x1e
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8390
    l.mfspr r5, r0, 0x8050
    LI      r6, 0x16
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8050
    l.mfspr r5, r0, 0x8050
    LI      r6, 0xfffffff7
    l.and   r5, r5, r6
    l.mtspr r0, r5, 0x8050
    l.mfspr r5, r0, 0x8110
    LI      r6, 0x1e
    l.or    r5, r5, r6
    l.mtspr r0, r5, 0x8110

    # panel reset line (soc/display.md, camera/screen.md "Reset line"): high 50 ms, low 100 ms, high 50 ms
    l.jal   reset_high
    l.nop
    LI      r5, 0x00100000
    l.jal   wait_r5
    l.nop
    l.jal   reset_low
    l.nop
    LI      r5, 0x00200000
    l.jal   wait_r5
    l.nop
    l.jal   reset_high
    l.nop
    LI      r5, 0x00100000
    l.jal   wait_r5
    l.nop
    # the maker's set-up of the panel (camera/screen.md, Set-up), 36 = a0 for this program
    LI      r3, 0xfd
    l.jal   cmd
    l.nop
    LI      r3, 0x06
    l.jal   dat
    l.nop
    LI      r3, 0x08
    l.jal   dat
    l.nop
    LI      r3, 0x61
    l.jal   cmd
    l.nop
    LI      r3, 0x07
    l.jal   dat
    l.nop
    LI      r3, 0x04
    l.jal   dat
    l.nop
    LI      r3, 0x62
    l.jal   cmd
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x04
    l.jal   dat
    l.nop
    LI      r3, 0x40
    l.jal   dat
    l.nop
    LI      r3, 0x65
    l.jal   cmd
    l.nop
    LI      r3, 0x08
    l.jal   dat
    l.nop
    LI      r3, 0x10
    l.jal   dat
    l.nop
    LI      r3, 0x21
    l.jal   dat
    l.nop
    LI      r3, 0x66
    l.jal   cmd
    l.nop
    LI      r3, 0x08
    l.jal   dat
    l.nop
    LI      r3, 0x10
    l.jal   dat
    l.nop
    LI      r3, 0x21
    l.jal   dat
    l.nop
    LI      r3, 0x67
    l.jal   cmd
    l.nop
    LI      r3, 0x21
    l.jal   dat
    l.nop
    LI      r3, 0x40
    l.jal   dat
    l.nop
    LI      r3, 0x68
    l.jal   cmd
    l.nop
    LI      r3, 0x9f
    l.jal   dat
    l.nop
    LI      r3, 0x30
    l.jal   dat
    l.nop
    LI      r3, 0x2a
    l.jal   dat
    l.nop
    LI      r3, 0x21
    l.jal   dat
    l.nop
    LI      r3, 0xb1
    l.jal   cmd
    l.nop
    LI      r3, 0x0f
    l.jal   dat
    l.nop
    LI      r3, 0x02
    l.jal   dat
    l.nop
    LI      r3, 0x04
    l.jal   dat
    l.nop
    LI      r3, 0xb4
    l.jal   cmd
    l.nop
    LI      r3, 0x01
    l.jal   dat
    l.nop
    LI      r3, 0xb5
    l.jal   cmd
    l.nop
    LI      r3, 0x02
    l.jal   dat
    l.nop
    LI      r3, 0x02
    l.jal   dat
    l.nop
    LI      r3, 0x0a
    l.jal   dat
    l.nop
    LI      r3, 0x14
    l.jal   dat
    l.nop
    LI      r3, 0xb6
    l.jal   cmd
    l.nop
    LI      r3, 0x44
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x9f
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x02
    l.jal   dat
    l.nop
    LI      r3, 0xe6
    l.jal   cmd
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0xff
    l.jal   dat
    l.nop
    LI      r3, 0xe7
    l.jal   cmd
    l.nop
    LI      r3, 0x01
    l.jal   dat
    l.nop
    LI      r3, 0x04
    l.jal   dat
    l.nop
    LI      r3, 0x03
    l.jal   dat
    l.nop
    LI      r3, 0x03
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x12
    l.jal   dat
    l.nop
    LI      r3, 0xe8
    l.jal   cmd
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x50
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0xec
    l.jal   cmd
    l.nop
    LI      r3, 0x52
    l.jal   dat
    l.nop
    LI      r3, 0xdf
    l.jal   cmd
    l.nop
    LI      r3, 0x11
    l.jal   dat
    l.nop
    LI      r3, 0xe0
    l.jal   cmd
    l.nop
    LI      r3, 0x04
    l.jal   dat
    l.nop
    LI      r3, 0x05
    l.jal   dat
    l.nop
    LI      r3, 0x0c
    l.jal   dat
    l.nop
    LI      r3, 0x0f
    l.jal   dat
    l.nop
    LI      r3, 0x0e
    l.jal   dat
    l.nop
    LI      r3, 0x10
    l.jal   dat
    l.nop
    LI      r3, 0x0f
    l.jal   dat
    l.nop
    LI      r3, 0x16
    l.jal   dat
    l.nop
    LI      r3, 0xe3
    l.jal   cmd
    l.nop
    LI      r3, 0x16
    l.jal   dat
    l.nop
    LI      r3, 0x10
    l.jal   dat
    l.nop
    LI      r3, 0x10
    l.jal   dat
    l.nop
    LI      r3, 0x0d
    l.jal   dat
    l.nop
    LI      r3, 0x0e
    l.jal   dat
    l.nop
    LI      r3, 0x09
    l.jal   dat
    l.nop
    LI      r3, 0x04
    l.jal   dat
    l.nop
    LI      r3, 0x05
    l.jal   dat
    l.nop
    LI      r3, 0xe1
    l.jal   cmd
    l.nop
    LI      r3, 0x2f
    l.jal   dat
    l.nop
    LI      r3, 0x76
    l.jal   dat
    l.nop
    LI      r3, 0xe4
    l.jal   cmd
    l.nop
    LI      r3, 0x75
    l.jal   dat
    l.nop
    LI      r3, 0x2f
    l.jal   dat
    l.nop
    LI      r3, 0xe2
    l.jal   cmd
    l.nop
    LI      r3, 0x26
    l.jal   dat
    l.nop
    LI      r3, 0x1f
    l.jal   dat
    l.nop
    LI      r3, 0x23
    l.jal   dat
    l.nop
    LI      r3, 0x36
    l.jal   dat
    l.nop
    LI      r3, 0x38
    l.jal   dat
    l.nop
    LI      r3, 0x3f
    l.jal   dat
    l.nop
    LI      r3, 0xe5
    l.jal   cmd
    l.nop
    LI      r3, 0x3f
    l.jal   dat
    l.nop
    LI      r3, 0x3a
    l.jal   dat
    l.nop
    LI      r3, 0x36
    l.jal   dat
    l.nop
    LI      r3, 0x20
    l.jal   dat
    l.nop
    LI      r3, 0x27
    l.jal   dat
    l.nop
    LI      r3, 0x26
    l.jal   dat
    l.nop
    LI      r3, 0xf6
    l.jal   cmd
    l.nop
    LI      r3, 0x01
    l.jal   dat
    l.nop
    LI      r3, 0x30
    l.jal   dat
    l.nop
    LI      r3, 0xf1
    l.jal   cmd
    l.nop
    LI      r3, 0x01
    l.jal   dat
    l.nop
    LI      r3, 0x01
    l.jal   dat
    l.nop
    LI      r3, 0x02
    l.jal   dat
    l.nop
    LI      r3, 0xfd
    l.jal   cmd
    l.nop
    LI      r3, 0xfa
    l.jal   dat
    l.nop
    LI      r3, 0xfc
    l.jal   dat
    l.nop
    LI      r3, 0x3a
    l.jal   cmd
    l.nop
    LI      r3, 0x55
    l.jal   dat
    l.nop
    LI      r3, 0x35
    l.jal   cmd
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x36
    l.jal   cmd
    l.nop
    LI      r3, 0xa0
    l.jal   dat
    l.nop
    LI      r3, 0x11
    l.jal   cmd
    l.nop
    LI      r5, 0x00400000
sleep_out:
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    sleep_out
    l.nop
    LI      r3, 0x3a
    l.jal   cmd
    l.nop
    LI      r3, 0x55
    l.jal   dat
    l.nop
    LI      r3, 0x20
    l.jal   cmd
    l.nop
    LI      r3, 0x29
    l.jal   cmd
    l.nop
    LI      r5, 0x00030000
on_wait:
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    on_wait
    l.nop
    l.jal   feed
    # the panel: order 0x36 = a0 (as one reads), window, then write memory as the last command
window:                           # one frame: from here to the ack, then again (soc/display.md steps 2-10)
    l.jal   feed
    LI      r3, 0x36
    l.jal   cmd
    l.nop
    LI      r3, 0xa0
    l.jal   dat
    l.nop
    LI      r3, 0x2a
    l.jal   cmd
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x01
    l.jal   dat
    l.nop
    LI      r3, 0x3f
    l.jal   dat
    l.nop
    LI      r3, 0x2b
    l.jal   cmd
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0x00
    l.jal   dat
    l.nop
    LI      r3, 0xef
    l.jal   dat
    l.nop
    LI      r3, 0x2c
    l.jal   cmd
    l.nop
    l.jal   pe2hi                 # data line high; the frame's bytes follow
    l.nop

    # compositor, as soc/display.md steps 3 to 8 (w = 320, h = 240, 1 to 1)
    SET     0xa800, 0
    SET     0xc800, 0
    SET     0xa804, 0x00809f00
    SET     0xc80c, 0
    SET     0xc810, 0x00ef013f
    SET     0xc820, 0x00ef013f
    SET     0xc828, 0x02100000    # luma
    SET     0xc830, 0x02120000    # chroma
    SET     0xc82c, 80            # bytes a line / 4
    SET     0xc834, 80
    SET     0xc920, 0x10000
    SET     0xc924, 0x10000
    SET     0xc928, 0x00ef013f
    SET     0xc92c, 0x00ef013f
    SET     0xc838, 0x4000
    SET     0xc818, 0x00052081
    SET     0xa840, 320
    SET     0xa844, 240
    SET     0xa848, 319
    SET     0xa84c, 239
    SET     0xa854, 0x000257ff
    SET     0xa85c, 0x02100008
    SET     0xa868, 0
    SET     0xa86c, 0
    # scaler filter, 40 words at 0xc880 (1 to 1 scaling)
    SET     0xc880, 0x40000000
    SET     0xc884, 0x00000000
    SET     0xc888, 0x40000000
    SET     0xc88c, 0x00000000
    SET     0xc890, 0x40000000
    SET     0xc894, 0x00000000
    SET     0xc898, 0x40000000
    SET     0xc89c, 0x00000000
    SET     0xc8a0, 0x40000000
    SET     0xc8a4, 0x00000000
    SET     0xc8a8, 0x40000000
    SET     0xc8ac, 0x00000000
    SET     0xc8b0, 0x40000000
    SET     0xc8b4, 0x00000000
    SET     0xc8b8, 0x40000000
    SET     0xc8bc, 0x00000000
    SET     0xc8c0, 0x00004000
    SET     0xc8c4, 0xff083efb
    SET     0xc8c8, 0xfc123af8
    SET     0xc8cc, 0xfa1e31f7
    SET     0xc8d0, 0xf82729f8
    SET     0xc8d4, 0xf7311efa
    SET     0xc8d8, 0xf83a12fc
    SET     0xc8dc, 0xfb3e08ff
    SET     0xc8e0, 0x40000000
    SET     0xc8e4, 0x00000000
    SET     0xc8e8, 0x40000000
    SET     0xc8ec, 0x00000000
    SET     0xc8f0, 0x40000000
    SET     0xc8f4, 0x00000000
    SET     0xc8f8, 0x40000000
    SET     0xc8fc, 0x00000000
    SET     0xc900, 0x40000000
    SET     0xc904, 0x00000000
    SET     0xc908, 0x40000000
    SET     0xc90c, 0x00000000
    SET     0xc910, 0x40000000
    SET     0xc914, 0x00000000
    SET     0xc918, 0x40000000
    SET     0xc91c, 0x00000000
    SET     0xa800, 0x11
    SET     0xc800, 3
    SET     0xa800, 0x13          # it goes

wait_done:
    l.jal   feed
    l.mfspr r4, r0, 0xa804        # bits 31 and 3 of 0xa804 ...
    l.andi  r5, r4, 8
    l.sfeqi r5, 0
    l.bf    wait_done
    l.nop
    l.sfltsi r4, 0
    l.bnf   wait_done
    l.nop
    l.mfspr r4, r0, 0xc80c        # ... and bit 0 of 0xc80c
    l.andi  r5, r4, 1
    l.sfeqi r5, 0
    l.bf    wait_done
    l.nop

    SET     0xc80c, 0
    SET     0xa804, 0x00800800    # acknowledge event 3
    SET     0xa800, 0x11

    # backlight: PMIC register 0x54, bit 6 (read it, set the bit, write it back)
    l.jal   bus_begin
    l.nop
    LI      r3, 0x54              # read register 0x54
    l.jal   bus_byte
    l.nop
    LI      r3, 0x00              # the byte that is read
    l.jal   bus_byte
    l.nop
    l.ori   r6, r3, 0x40          # r6 = value with bit 6 set
    LI      r3, 0x55              # write register 0x54
    l.jal   bus_byte
    l.nop
    l.or    r3, r6, r6
    l.jal   bus_byte
    l.nop
    l.jal   bus_end
    l.nop

    l.j     window                # next frame
    l.nop

hang:                             # keep the picture; keep the watchdog fed
    l.jal   feed
    l.nop
    LI      r5, 0x00400000
spin:
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    spin
    l.nop
    l.j     hang
    l.nop

# fill(r3 = address, r4 = words, r5 = value); leaf; returns through r9
fill:
    l.sfeqi r4, 0
    l.bf    fill_done
    l.nop
    l.sw    0(r3), r5
    l.addi  r3, r3, 4
    l.addi  r4, r4, -1
    l.j     fill
    l.nop
fill_done:
    l.jr    r9
    l.nop

# cmd(r3 = byte): command (PE2 low); dat(r3 = byte): data (PE2 high); both wait ~200 instructions
cmd:
    l.mfspr r4, r0, 0x8010
    l.addi  r5, r0, -5            # clear bit 2
    l.and   r4, r4, r5
    l.mtspr r0, r4, 0x8010
    l.j     put
    l.nop
dat:
    l.mfspr r4, r0, 0x8010
    l.ori   r4, r4, 4             # set bit 2
    l.mtspr r0, r4, 0x8010
put:
    l.mtspr r0, r3, 0xa858
pw:
    l.mfspr r4, r0, 0xa804        # wait for bit 31: ready for the next byte
    l.sfltsi r4, 0
    l.bnf   pw
    l.nop
    LI      r5, 200
pn:
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    pn
    l.nop
    l.jr    r9
    l.nop

pe2hi:
    l.mfspr r4, r0, 0x8010
    l.ori   r4, r4, 4
    l.mtspr r0, r4, 0x8010
    LI      r5, 200
pe2n:
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    pe2n
    l.nop
    l.jr    r9
    l.nop

# PMIC bus (0x88e0 control, 0x88ec data): begin, one byte (r3 in, answer in r3), end; leaves r9 alone
bus_begin:
    l.mfspr r4, r0, 0x88e0
    l.ori   r4, r4, 0x140         # selected
    l.mtspr r0, r4, 0x88e0
    l.jr    r9
    l.nop
bus_byte:
    l.mtspr r0, r3, 0x88ec
bb_wait:
    l.mfspr r4, r0, 0x88e0       # wait until bit 3 is 0
    l.andi  r4, r4, 8
    l.sfnei r4, 0
    l.bf    bb_wait
    l.nop
    l.mfspr r3, r0, 0x88ec       # the answer
    l.jr    r9
    l.nop
bus_end:
    l.mfspr r4, r0, 0x88e0
    l.addi  r5, r0, -257          # clear bit 8
    l.and   r4, r4, r5
    l.mtspr r0, r4, 0x88e0
    l.jr    r9
    l.nop

# reset line: 886c bit 10 is the line, 886c bits 1:0 and 8874 bit 8 (clear = high), field 29:27 = 2 with it
reset_high:
    l.mfspr r4, r0, 0x886c
    l.ori   r4, r4, 3
    l.mtspr r0, r4, 0x886c
    l.mfspr r4, r0, 0x8874
    l.addi  r5, r0, -257          # clear bit 8
    l.and   r4, r4, r5
    l.mtspr r0, r4, 0x8874
    l.mfspr r4, r0, 0x886c
    LI      r5, 0xc7ffbfff        # old & ~0x38000400
    l.and   r4, r4, r5
    LI      r5, 0x10000400        # | 0x10000400
    l.or    r4, r4, r5
    l.mtspr r0, r4, 0x886c
    l.jr    r9
    l.nop
reset_low:
    l.mfspr r4, r0, 0x886c
    LI      r5, 0xfffffbff        # clear bit 10
    l.and   r4, r4, r5
    l.mtspr r0, r4, 0x886c
    l.mfspr r4, r0, 0x8874
    l.ori   r4, r4, 0x100         # set bit 8
    l.mtspr r0, r4, 0x8874
    l.jr    r9
    l.nop
# wait_r5: r5 turns of a loop (about 1 ms per 20,000 turns at 96 MHz); leaf
wait_r5:
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    wait_r5
    l.nop
    l.jr    r9
    l.nop

# feed: watchdog 0x880c = 0x50005 (1.8 s more); leaf
feed:
    LI      r3, 0x00050005
    l.mtspr r0, r3, 0x880c
    l.jr    r9
    l.nop
