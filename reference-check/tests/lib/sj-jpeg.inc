# The JPEG block at 0xc000 (docs/hardware/soc/jpeg.md): its reset, and the tables
# that a decode or an encode needs. The tables are made here from a blob of counts and
# symbols (layout in the 43/44 programs' comments): "first code" and "number of symbols
# before" for the decoder (jpeg.md, Decode), codes by symbol for the encoder (Encode).
# Routines: call with l.jal, return with l.jr r9. Uses r3..r20 and the stack.
# r24 bit F_NOGATE_J: the clock gate 31 is left closed; F_NOTAB: the decoder tables are not made.

    .set F_NOGATE_J, 0x1
    .set F_NOTAB,    0x2

# jpeg_reset: jpeg.md "Reset, both ways": interrupt lines 16 and 22 masked (cleared in 0x4800),
# gate 31 open, bit 2 of 0x8880 down, 1 ms, up, 1 ms; 0xc000 and 0xb800 = 0; the filter words;
# 0xc148; 0xc0b0. Uses r3..r9 and the stack.
jpeg_reset:
    l.addi  r1, r1, -4
    l.sw    0(r1), r9
    CLRBITS 0x4800, 0x00410000        # lines 16 and 22 masked (interrupts.md: enable bits)
    IFFLAG  F_NOGATE_J, 1f
    CLRBITS 0x8840, 0x80000000        # gate 31 open
    l.j     2f
    l.nop
1:  SETBITS 0x8840, 0x80000000        # flag: gate 31 closed (1 stops the block's clock)
2:  CLRBITS 0x8880, 0x4               # bit 2 down, 1 ms, up, 1 ms
    l.ori   r3, r0, 1
    l.jal   delay_ms
    l.nop
    SETBITS 0x8880, 0x4
    l.ori   r3, r0, 1
    l.jal   delay_ms
    l.nop
    SETSPR  0xc000, 0
    SETSPR  0xb800, 0
    l.ori   r3, r0, 0xc084            # 8 words from 0xc084
    l.movhi r4, hi(sj_jpgfilt_a)
    l.ori   r4, r4, lo(sj_jpgfilt_a)
    l.ori   r5, r0, 8
    l.jal   sj_put_words
    l.nop
    l.ori   r3, r0, 0xc0c4            # 32 words from 0xc0c4
    l.movhi r4, hi(sj_jpgfilt_b)
    l.ori   r4, r4, lo(sj_jpgfilt_b)
    l.ori   r5, r0, 32
    l.jal   sj_put_words
    l.nop
    SETSPR  0xc148, 0x22105105        # hex, as the page writes it
    SETSPR  0xc0b0, 0xffc
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 4
    l.jr    r9
    l.nop

# jpeg_copy: r3 = source, r4 = destination, r5 = bytes. Leaf. Uses r3..r8.
jpeg_copy:
    l.sfeqi r5, 0
    l.bf    2f
    l.nop
1:  l.lbz   r6, 0(r3)
    l.sb    0(r4), r6
    l.addi  r3, r3, 1
    l.addi  r4, r4, 1
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
    l.nop
2:  l.jr    r9
    l.nop

# jpeg_zero: r3 = destination, r4 = bytes. Leaf. Uses r3..r6.
jpeg_zero:
    l.sfeqi r4, 0
    l.bf    2f
    l.nop
1:  l.sb    0(r3), r0
    l.addi  r3, r3, 1
    l.addi  r4, r4, -1
    l.sfnei r4, 0
    l.bf    1b
    l.nop
2:  l.jr    r9
    l.nop

# jpeg_sum: r3 = counts (16 bytes). Returns r3 = their sum. Leaf. Uses r3..r7.
jpeg_sum:
    l.ori   r4, r0, 0
    l.ori   r5, r0, 0
1:  l.lbz   r6, 0(r3)
    l.add   r4, r4, r6
    l.addi  r3, r3, 1
    l.addi  r5, r5, 1
    l.sfltui r5, 16
    l.bf    1b
    l.nop
    l.ori   r3, r4, 0
    l.jr    r9
    l.nop

# jpeg_codes: r3 = counts, r4 = codes out (2 bytes each, low byte first), r5 = number of
# symbols before each length out (1 byte each). jpeg.md, Decode: code from 0; for each length
# store the code and the symbols so far; code = (code + count) * 2. Leaf. Uses r3..r11.
jpeg_codes:
    l.ori   r6, r0, 0                 # code
    l.ori   r7, r0, 0                 # symbols so far
    l.ori   r8, r0, 0                 # length - 1
1:  l.sfgeui r8, 16
    l.bf    2f
    l.nop
    l.slli  r10, r8, 1
    l.add   r10, r10, r4
    l.sb    0(r10), r6
    l.srli  r11, r6, 8
    l.sb    1(r10), r11
    l.add   r10, r5, r8
    l.sb    0(r10), r7
    l.add   r10, r3, r8
    l.lbz   r11, 0(r10)               # count of this length
    l.add   r7, r7, r11
    l.add   r6, r6, r11
    l.slli  r6, r6, 1
    l.addi  r8, r8, 1
    l.j     1b
    l.nop
2:  l.jr    r9
    l.nop

# jpeg_canon: r3 = counts, r4 = symbols, r5 = entries out (2 bytes per symbol, indexed by
# symbol): ((length - 1) << 12) | code, the canonical codes in order (jpeg.md, Encode).
# Leaf. Uses r3..r15.
jpeg_canon:
    l.ori   r6, r0, 0                 # code
    l.ori   r7, r0, 0                 # index into the symbols
    l.ori   r8, r0, 0                 # length - 1
1:  l.sfgeui r8, 16
    l.bf    2f
    l.nop
    l.add   r10, r3, r8
    l.lbz   r11, 0(r10)               # count of this length
    l.ori   r12, r0, 0                # codes of this length done
3:  l.sfgeu r12, r11
    l.bf    4f
    l.nop
    l.add   r13, r4, r7
    l.lbz   r13, 0(r13)               # the symbol
    l.slli  r14, r8, 12
    l.or    r14, r14, r6              # entry
    l.slli  r15, r13, 1
    l.add   r15, r15, r5
    l.sb    0(r15), r14
    l.srli  r14, r14, 8
    l.sb    1(r15), r14
    l.addi  r6, r6, 1
    l.addi  r7, r7, 1
    l.addi  r12, r12, 1
    l.j     3b
    l.nop
4:  l.slli  r6, r6, 1
    l.addi  r8, r8, 1
    l.j     1b
    l.nop
2:  l.jr    r9
    l.nop

# jpeg_tables_dec: the decoder's tables at 0x66400 (jpeg.md, Decode): 796 bytes cleared,
# quantizers at +0 and +64, first codes at +256+32j, symbols before at +384+16j, symbols
# at +448 (DC 0), +460 (DC 1), +472 (AC 0), +634 (AC 1). r3 = the blob. Uses r3..r20, stack.
jpeg_tables_dec:
    l.addi  r1, r1, -24
    l.sw    0(r1), r9
    l.sw    4(r1), r3                 # the blob
    l.movhi r3, 0x0006
    l.ori   r3, r3, 0x6400
    l.ori   r4, r0, 796
    l.jal   jpeg_zero
    l.nop
    l.lwz   r3, 4(r1)
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x6400
    l.ori   r5, r0, 64
    l.jal   jpeg_copy                 # quantizer 0 (file order)
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 64
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x6440
    l.ori   r5, r0, 64
    l.jal   jpeg_copy                 # quantizer 1
    l.nop
    l.ori   r20, r0, 0                # j
1:  l.sfgeui r20, 4
    l.bf    2f
    l.nop
    # first codes and symbols before, table j
    l.lwz   r3, 4(r1)
    l.slli  r4, r20, 4
    l.add   r3, r3, r4
    l.addi  r3, r3, 128               # counts of table j
    l.sw    8(r1), r3
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x6400
    l.slli  r5, r20, 5
    l.add   r4, r4, r5
    l.addi  r4, r4, 256               # first codes of table j
    l.movhi r5, 0x0006
    l.ori   r5, r5, 0x6400
    l.slli  r6, r20, 4
    l.add   r5, r5, r6
    l.addi  r5, r5, 384               # symbols before, table j
    l.jal   jpeg_codes
    l.nop
    # the symbols of table j: from the blob, n of them, to their place
    l.lwz   r3, 8(r1)
    l.jal   jpeg_sum
    l.nop
    l.ori   r5, r3, 0                 # n
    l.lwz   r3, 4(r1)
    l.slli  r4, r20, 8
    l.add   r3, r3, r4
    l.addi  r3, r3, 256               # symbols of table j in the blob
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x6400
    l.ori   r6, r0, 448
    l.sfeqi r20, 1
    l.bnf   4f
    l.nop
    l.ori   r6, r0, 460
4:  l.sfeqi r20, 2
    l.bnf   5f
    l.nop
    l.ori   r6, r0, 472
5:  l.sfeqi r20, 3
    l.bnf   6f
    l.nop
    l.ori   r6, r0, 634
6:  l.add   r4, r4, r6
    l.sw    16(r1), r20
    l.jal   jpeg_copy
    l.nop
    l.lwz   r20, 16(r1)
    l.addi  r20, r20, 1
    l.j     1b
    l.nop
2:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 24
    l.jr    r9
    l.nop

# jpeg_tables_enc: the encoder's tables at 0x66000 (jpeg.md, Encode): quantizers at +0 and +64,
# counts at +128+16j, symbols at +192 (DC 0), +220 (DC 1), +248 (AC 0), +426 (AC 1); codes by
# symbol at 0x66c00 (DC 0), 0x66c20 (DC 1), 0x66800 (AC 0), 0x66a00 (AC 1). r3 = the blob.
jpeg_tables_enc:
    l.addi  r1, r1, -8
    l.sw    0(r1), r9
    l.sw    4(r1), r3
    l.lwz   r3, 4(r1)
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x6000
    l.ori   r5, r0, 128               # quantizers (+0..+127) and the counts below
    l.jal   jpeg_copy
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 128               # counts: 16 bytes each, DC 0, DC 1, AC 0, AC 1
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x6080
    l.ori   r5, r0, 64
    l.jal   jpeg_copy
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 256               # DC 0 symbols
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x60c0
    l.ori   r5, r0, 12
    l.jal   jpeg_copy
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 512               # DC 1 symbols
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x60dc
    l.ori   r5, r0, 12
    l.jal   jpeg_copy
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 768               # AC 0 symbols
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x60f8
    l.ori   r5, r0, 162
    l.jal   jpeg_copy
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 1024              # AC 1 symbols
    l.movhi r4, 0x0006
    l.ori   r4, r4, 0x61aa
    l.ori   r5, r0, 162
    l.jal   jpeg_copy
    l.nop
    # codes by symbol: (counts, symbols, entries)
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 128
    l.lwz   r4, 4(r1)
    l.addi  r4, r4, 256
    l.movhi r5, 0x0006
    l.ori   r5, r5, 0x6c00
    l.jal   jpeg_canon                # DC 0
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 144
    l.lwz   r4, 4(r1)
    l.addi  r4, r4, 512
    l.movhi r5, 0x0006
    l.ori   r5, r5, 0x6c20
    l.jal   jpeg_canon                # DC 1
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 160
    l.lwz   r4, 4(r1)
    l.addi  r4, r4, 768
    l.movhi r5, 0x0006
    l.ori   r5, r5, 0x6800
    l.jal   jpeg_canon                # AC 0
    l.nop
    l.lwz   r3, 4(r1)
    l.addi  r3, r3, 176
    l.lwz   r4, 4(r1)
    l.addi  r4, r4, 1024
    l.movhi r5, 0x0006
    l.ori   r5, r5, 0x6a00
    l.jal   jpeg_canon                # AC 1
    l.nop
    l.lwz   r9, 0(r1)
    l.addi  r1, r1, 8
    l.jr    r9
    l.nop
