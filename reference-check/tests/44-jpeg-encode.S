# The JPEG block encodes a 64 x 48 NV21 picture (docs/hardware/soc/jpeg.md, Encode) into a file
# at 0x02300000. The picture: luma at 0x02200000, VU pairs at 0x02200c00 (--ram 2200000:nv21.bin).
# The tables: a blob at 0x02080000 (--ram 2080000:blob_enc.bin, the annex K Huffman tables and
# quality-50 quantizers, layout as in 43-jpeg-decode.S). Flag word at 0x3800: 1 the clock gate 31
# left closed; 0x2 no writes to 0xc0a4 (the page's unexplained step); 0x4 the end without bits 29:28.
# The end of the file is printed (0xc01c; the FF D9 search is done on the host).
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .include "sj-flags.inc"
    .include "sj-report.inc"
    .include "sj-cache.inc"
    .include "sj-jpeg.inc"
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
    RAM_START
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop

    # the picture is written back (it is an input), the output's lines dropped
    l.movhi r3, 0x0220
    l.ori   r4, r0, 4608
    l.ori   r5, r0, 0x180c
    l.jal   sj_cache
    l.nop
    l.movhi r3, 0x0230
    l.movhi r4, 0x0001
    l.ori   r5, r0, 0x1814
    l.jal   sj_cache
    l.nop

    l.jal   jpeg_reset
    l.nop
    l.movhi r3, 0x0208
    l.jal   jpeg_tables_enc
    l.nop

    # the registers, in the order of the page (Encode)
    SETSPR  0xc000, 0x0440ec01        # field 26:23 = 8
    SETSPR  0xc00c, 0x00400030        # 64 << 16, 48
    SETSPR  0xc078, 0x00400030
    SETSPR  0xc07c, 0x10000
    SETSPR  0xc080, 0x10000
    SETSPR  0xc03c, 0x80000055
    SETSPR  0xc0b0, 0xffffffff
    SETSPR  0xc030, 0x03000258        # not explained by the page
    SETSPR  0xc010, 0x02300000        # where the file goes
    SETSPR  0xc014, 0x32310000        # its end: 0x02300000 + 0x10000, with bits 29:28 set
    IFFLAG  F_NOBITS2829, 1f
    SETSPR  0xc014, 0x02310000        # flag: the end without the bits 29:28
1:    SETSPR  0xc020, 0x02200000        # brightness plane
    SETSPR  0xc024, 0x02200c00        # colour plane (NV21)
    SETBITS 0xc000, 0x100             # bit 8: go
    IFFLAG  F_NO0C0A4, 2f
    SETSPR  0xc0a4, 8
    SETSPR  0xc0a4, 0x320             # 800
2:
    l.ori   r26, r0, 2000
2:  l.mfspr r3, r0, 0xc040
    l.andi  r4, r3, 0x40
    l.sfnei r4, 0
    l.bf    3f
    l.nop
    l.ori   r3, r0, 1
    l.jal   delay_ms
    l.nop
    l.addi  r26, r26, -1
    l.sfnei r26, 0
    l.bf    2b
    l.nop
    l.ori   r28, r28, 1               # no done in time
    l.j     5f
    l.nop
3:  l.mfspr r3, r0, 0xc040
    l.movhi r4, 0
    l.ori   r4, r0, 0x3120
    l.and   r4, r3, r4
    l.sfnei r4, 0
    l.bf    4f
    l.nop
    l.ori   r4, r0, 0x89
    l.and   r4, r3, r4
    l.sfeqi r4, 0
    l.bf    6f
    l.nop
    l.andi  r4, r3, 0x40
    l.sfeqi r4, 0
    l.bf    4f
    l.nop
6:  l.j     7f
    l.nop
4:  l.ori   r28, r28, 1               # an error
7:  l.movhi r7, hi(msg_st)
    l.ori   r7, r7, lo(msg_st)
    l.jal   sj_show
    l.nop
    # the end of the file: 0xc01c (the page rounds it up to 8 and looks back for FF D9: on the host)
5:  l.movhi r7, hi(msg_end)
    l.ori   r7, r7, lo(msg_end)
    l.mfspr r3, r0, 0xc01c
    l.jal   sj_show
    l.nop
    l.movhi r21, 0x0230
    l.ori   r21, r21, 0
    l.movhi r7, hi(msg_head)
    l.ori   r7, r7, lo(msg_head)
    l.lbz   r3, 0(r21)
    l.jal   sj_show
    l.nop
    l.movhi r7, hi(msg_head)
    l.ori   r7, r7, lo(msg_head)
    l.lbz   r3, 1(r21)
    l.jal   sj_show
    l.nop

    SETBITS 0xc000, 0x80              # stop, as after a decode
    SETSPR  0xc000, 0
    SETSPR  0xc0b0, 0xffc
    SETSPR  0xc010, 0
    SETSPR  0xc014, 0
    SETSPR  0xc020, 0
    SETSPR  0xc024, 0
    l.movhi r7, hi(msg_fin)
    l.ori   r7, r7, lo(msg_fin)
    l.sfeqi r28, 0
    l.bf    8f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
8:  l.jal   uart_puts
    l.nop
9:  l.j     9b
    l.nop

    .section .bytes, "a"
msg_1:    .asciz "JPEG encode, 64 x 48 NV21 to a file at 0x02300000\n"
msg_st:   .asciz "status 0xc040 (bit 6 = done): "
msg_end:  .asciz "0xc01c (end of file, the block's count): "
msg_head: .asciz "file byte: "
msg_fin:  .asciz "stopped; check the file on the host\n"
msg_fail: .asciz "FAIL\n"
    .text
