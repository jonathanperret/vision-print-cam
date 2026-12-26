# The data cache around a block's work on RAM (docs/hardware/soc/cpu.md, "Caches and
# DMA"): sj_cache writes back (0x180c) or writes back and drops (0x1814) the lines of
# a range, in pieces of at most 255 lines + 1 (the count register 0x181c is "less one").
# r3 = address (a multiple of 16), r4 = bytes (a multiple of 16), r5 = register
# (0x180c or 0x1814). Uses r3..r9 and the stack.
sj_cache:
    l.addi  r1, r1, -16
    l.sw    0(r1), r9
    l.sw    4(r1), r3                 # address
    l.sw    8(r1), r4                 # bytes left
    l.sw    12(r1), r5                # the register
1:  l.lwz   r6, 8(r1)
    l.sfeqi r6, 0
    l.bf    2f
    l.nop
    l.ori   r7, r6, 0                 # n = the bytes left, at most 4080 (255 lines)
    l.sfgtui r6, 4080
    l.bnf   3f
    l.nop
    l.ori   r7, r0, 4080
3:  l.srli  r8, r7, 4
    l.addi  r8, r8, -1
    l.mtspr r0, r8, 0x181c            # lines, less one
    l.lwz   r5, 12(r1)
    l.lwz   r3, 4(r1)
    l.mtspr r5, r3, 0                 # the range's first line
    l.add   r3, r3, r7
    l.sw    4(r1), r3
    l.sub   r6, r6, r7
    l.sw    8(r1), r6
    l.j     1b
    l.nop
2:  l.lwz   r9, 0(r1)
    l.addi  r1, r1, 16
    l.jr    r9
    l.nop
