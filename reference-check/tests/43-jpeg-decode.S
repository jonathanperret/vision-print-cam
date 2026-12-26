# The JPEG block decodes a baseline 4:2:0 file (docs/hardware/soc/jpeg.md, Decode) to NV21.
# The file is in RAM at 0x02100000 (--ram 2100000:in75.bin, 64 x 48), its tables and header
# values in a blob at 0x02080000 (--ram 2080000:blob_dec.bin, made by the host from the file's
# DQT, DHT and SOS; layout in the blob's comment below). The output: luma at 0x02200000,
# VU pairs at 0x02200c00. Flag word at 0x3800 (--ram 3800:FILE, bits in lib/sj-flags.inc
# and sj-jpeg.inc): 1 the clock gate 31 left closed; 2 the decoder's tables not made.
#
# Blob: +0 quantizer 0, +64 quantizer 1 (file order); +128+16j counts of table j (0 DC 0,
# 1 DC 1, 2 AC 0, 3 AC 1); +256+256j its symbols; +1280 the scan's first byte (u32);
# +1284 width, +1286 height (u16 each); +1292 the file's length (u32); +1296 the word for 0xc04c;
# +1300 the word for 0xc000 (0x60000023, or 0x60010023 when the first component's vertical is 1).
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

    # the blob's header values
    l.movhi r23, 0x0208
    l.lwz   r22, 1280(r23)            # scan start, absolute
    l.lwz   r21, 1292(r23)            # file length
    l.lhz   r20, 1284(r23)            # width
    l.lhz   r19, 1286(r23)            # height

    # the file's end: 64 zero bytes after it (jpeg.md, "no end of input"), then a write-back
    l.movhi r3, 0x0210
    l.add   r3, r3, r21
    l.ori   r4, r0, 64
    l.jal   jpeg_zero
    l.nop
    l.movhi r3, 0x0210
    l.ori   r4, r0, 0x0400            # 1 KiB of the file, for the write-back
    l.ori   r5, r0, 0x180c
    l.jal   sj_cache
    l.nop

    l.jal   jpeg_reset
    l.nop
    IFFLAG  F_NOTAB, 1f
    l.movhi r3, 0x0208
    l.ori   r3, r3, 0
    l.jal   jpeg_tables_dec
    l.nop
1:
    # the output picture: drop its lines before the block writes it (jpeg.md, Caches)
    l.movhi r3, 0x0220
    l.ori   r4, r0, 0x1000
    l.ori   r5, r0, 0x1814
    l.jal   sj_cache
    l.nop

    # the header values (jpeg.md, Decode, the table of registers)
    l.movhi r23, 0x0208
    l.lwz   r18, 1300(r23)            # the config word of 0xc000 (bit 16: vertical sampling 1)
    l.mtspr r0, r18, 0xc000
    SETSPR  0xc004, 0
    l.slli  r3, r20, 16
    l.or    r3, r3, r19
    l.mtspr r0, r3, 0xc00c            # width << 16, height
    l.movhi r3, 0x0220
    l.mtspr r0, r3, 0xc010            # brightness plane
    l.ori   r3, r3, 0x0c00
    l.mtspr r0, r3, 0xc014            # VU pairs
    l.srli  r3, r22, 2                # scan start, rounded down to 4 (andi would clear the top half)
    l.slli  r3, r3, 2
    l.mtspr r0, r3, 0xc020
    SETSPR  0xc024, 0
    SETSPR  0xc028, 0
    l.andi  r3, r22, 3                # the bits cut off, times 8
    l.slli  r3, r3, 3
    l.mtspr r0, r3, 0xc02c
    SETSPR  0xc034, 0
    SETSPR  0xc03c, 0x80000160
    l.lwz   r3, 1296(r23)             # the sampling word of 0xc04c
    l.mtspr r0, r3, 0xc04c
    l.slli  r3, r20, 16
    l.or    r3, r3, r19
    l.mtspr r0, r3, 0xc078            # result: the same size
    SETSPR  0xc07c, 0x10000           # horizontal ratio, 1
    SETSPR  0xc080, 0x10000           # vertical ratio, 1
    l.slli  r3, r20, 16
    l.or    r3, r3, r20
    l.mtspr r0, r3, 0xc0c0            # file's width << 16, bytes from line to line
    # go, wait for done (bit 6 of 0xc040), check the error bits
    l.srli  r3, r18, 16               # go: 20000063, with bit 16 as the config word has it
    l.andi  r3, r3, 1
    l.slli  r3, r3, 16
    l.movhi r4, 0x2000
    l.or    r3, r3, r4
    l.ori   r3, r3, 0x63
    l.mtspr r0, r3, 0xc000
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
    l.j     4f
    l.nop
3:  l.mfspr r3, r0, 0xc040
    l.movhi r4, 0
    l.ori   r4, r0, 0x3120
    l.and   r4, r3, r4
    l.sfeqi r4, 0
    l.bf    5f
    l.nop
    l.ori   r28, r28, 1               # an error bit
5:  l.movhi r7, hi(msg_st)
    l.ori   r7, r7, lo(msg_st)
    l.ori   r3, r3, 0
    l.jal   sj_show
    l.nop
4:  SETBITS 0xc000, 0x80              # stop, as jpeg.md says
    SETSPR  0xc000, 0
    SETSPR  0xc0b0, 0xffc
    SETSPR  0xc010, 0
    SETSPR  0xc014, 0
    SETSPR  0xc020, 0
    SETSPR  0xc024, 0
    l.movhi r3, 0x0220
    l.ori   r4, r0, 0x1000
    l.ori   r5, r0, 0x1814            # drop the output's lines again, before the CPU reads them
    l.jal   sj_cache
    l.nop
    l.sfeqi r28, 0
    l.bf    6f
    l.nop
    l.movhi r7, hi(msg_fail)
    l.ori   r7, r7, lo(msg_fail)
    l.j     7f
    l.nop
6:  l.movhi r7, hi(msg_pass)
    l.ori   r7, r7, lo(msg_pass)
7:  l.jal   uart_puts
    l.nop
8:  l.j     8b
    l.nop

    .section .bytes, "a"
msg_1:    .asciz "JPEG decode, 64 x 48 4:2:0 to NV21 at 0x02200000\n"
msg_st:   .asciz "status 0xc040 (bit 6 = done): "
msg_pass: .asciz "PASS (the planes are checked on the host)\n"
msg_fail: .asciz "FAIL\n"
    .text
