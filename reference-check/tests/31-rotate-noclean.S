# The rotation engine (copy.md, "Rotation engine"): a 16 x 8 luma plane in RAM (pitch 64),
# turned a quarter to the left into 8 x 16 (pitch 32), checked byte by byte in RAM.
# Rule from copy.md: the last column of the source becomes the first line of the result,
# so result[r][c] = source[c][15 - r].
# Source at 0x02108000 (multiple of 64), destination at 0x0210a000 (multiple of 32).
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    RAM_START
    l.movhi r7, hi(msg_1)
    l.ori   r7, r7, lo(msg_1)
    l.jal   uart_puts
    l.nop
    SETBITS 0x1800, 0x1               # data cache on (cpu.md), so that the cleaning matters

    # the source: byte y*16 + x at line y (pitch 64), x = 0..15, y = 0..7
    l.movhi r10, 0x0210
    l.ori   r10, r10, 0x8000
    l.ori   r11, r0, 0                # y
1:  l.ori   r12, r0, 0                # x
2:  l.slli  r13, r11, 4
    l.add   r13, r13, r12             # value y*16 + x
    l.slli  r14, r11, 6
    l.add   r14, r14, r12
    l.add   r14, r14, r10
    l.sb    0(r14), r13
    l.addi  r12, r12, 1
    l.sfltui r12, 16
    l.bf    2b
    l.nop
    l.addi  r11, r11, 1
    l.sfltui r11, 8
    l.bf    1b
    l.nop
    # the destination: 0xee, 16 lines of 32 bytes
    l.movhi r10, 0x0210
    l.ori   r10, r10, 0xa000
    l.ori   r12, r0, 512
3:  l.ori   r13, r0, 0xee
    l.sb    0(r10), r13
    l.addi  r10, r10, 1
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    3b
    l.nop
    # clean both from the data cache (cpu.md: count less one, then the address; 32 lines each)
    l.ori   r4, r0, 31
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0210
    l.ori   r4, r4, 0x8000
    l.nop                             # MISTAKE: src not cleaned
    l.ori   r4, r0, 31
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0210
    l.ori   r4, r4, 0xa000
    l.mtspr r0, r4, 0x180c            # clean dst

    # the engine (copy.md step 1 to 5): gate open, one plane, sizes, planes, pitches, go
    CLRBITS 0x8844, 0x4               # rotation engine gate (bit 2) MARK-GATE
    SETSPR  0x898c, 0x3               # on, and bit 1: one plane of bytes (NV21 would be 1)
    SETSPR  0x89a8, 0x1               # done flag, cleared
    SETSPR  0x89a0, 0x0007000f        # (h-1) << 16 | (w-1) of the source: 7, 15
    SETSPR  0x8990, 0x02108000        # source planes
    SETSPR  0x8994, 0x02108000
    SETSPR  0x8998, 0x0210a000        # destination
    SETSPR  0x899c, 0x0210a000
    SETSPR  0x89a4, 0x00080010        # destination pitch / 4 << 16 | source pitch / 4: 8, 16
    SETBITS 0x898c, 0x80000000        # bit 31: it goes

    # wait for bit 0 of 0x89a8 (done), at most about 100 ms
    l.movhi r20, 0x0010
4:  l.mfspr r3, r0, 0x89a8
    l.andi  r3, r3, 1
    l.sfnei r3, 0
    l.bf    5f
    l.nop
    l.addi  r20, r20, -1
    l.sfnei r20, 0
    l.bf    4b
    l.nop
    l.movhi r7, hi(msg_stall)
    l.ori   r7, r7, lo(msg_stall)
    l.jal   uart_puts
    l.nop
    l.j     hang
    l.nop
5:  SETSPR  0x89a8, 0x1               # write 1 back: done

    # drop the destination from the cache, then check it
    l.ori   r4, r0, 31
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0210
    l.ori   r4, r4, 0xa000
    l.mtspr r0, r4, 0x1814

    # result[r][c] at dst + r*32 + c must be c*16 + (15 - r): count the wrong ones
    l.movhi r19, 0x0210
    l.ori   r19, r19, 0xa000
    l.ori   r20, r0, 0                # mismatches
    l.ori   r16, r0, 0                # r, 0..15
6:  l.ori   r17, r0, 0                # c, 0..7
7:  l.slli  r18, r16, 5
    l.add   r18, r18, r17
    l.add   r18, r18, r19
    l.lbz   r3, 0(r18)                # the byte the engine wrote
    l.slli  r21, r17, 4
    l.ori   r22, r0, 15
    l.sub   r22, r22, r16
    l.add   r21, r21, r22             # what copy.md's rule gives
    l.sfeq  r3, r21
    l.bf    8f
    l.nop
    l.addi  r20, r20, 1
8:  l.addi  r17, r17, 1
    l.sfltui r17, 8
    l.bf    7b
    l.nop
    l.addi  r16, r16, 1
    l.sfltui r16, 16
    l.bf    6b
    l.nop

    l.movhi r7, hi(msg_2)
    l.ori   r7, r7, lo(msg_2)
    l.jal   uart_puts
    l.nop
    l.or    r3, r20, r0
    l.jal   uart_hex                  # mismatches, 8 hex digits
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

    .section .bytes, "a"
msg_1: .asciz "rotate: source made, cleaned, engine started\n"
msg_stall: .asciz "rotate: engine did not finish\n"
msg_2: .asciz "rotate: mismatches (of 128): "
msg_nl: .asciz "\n"
    .balign 4
