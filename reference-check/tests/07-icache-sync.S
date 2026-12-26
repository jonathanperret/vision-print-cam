# cpu.md, "Caches": after writing code, write the data cache back over it, then clear
# bit 0 of 0x2000, write 0 to 0x2008 and set the bit again. This program runs a
# routine in the RAM chip, overwrites it, calls it again without the steps, then with
# them. Run it with --cache-contents: otherwise the emulator does not keep the caches'
# contents and cannot show a stale line.
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    RAM_START
    # caches off, instruction cache emptied (cpu.md)
    CLRBITS 0x2000, 0x1
    CLRBITS 0x1800, 0x1
    SETSPR  0x2008, 0
    # copy version 1 of the routine to 0x02001000 (three words)
    l.movhi r10, 0x0200
    l.ori   r10, r10, 0x1000
    l.movhi r5, hi(rout_v1)
    l.ori   r5, r5, lo(rout_v1)
    l.jal   copy3
    l.nop
    # caches on
    SETBITS 0x1800, 0x1
    SETBITS 0x2000, 0x1
    # call it: the instruction cache now holds version 1
    l.jalr  r10
    l.nop
    l.or    r20, r11, r0              # r11 = 1 expected
    # overwrite with version 2, without any sync
    l.movhi r5, hi(rout_v2)
    l.ori   r5, r5, lo(rout_v2)
    l.jal   copy3
    l.nop
    l.jalr  r10
    l.nop
    l.or    r21, r11, r0              # 1 if stale (the cache), 2 if not
    # the steps of cpu.md: data cache written back, instruction cache off, emptied, on
    SETSPR  0x181c, 0x7               # 8 lines of 16 bytes, less one
    SETSPR  0x180c, 0x02001000        # write changed lines back, keep them
    CLRBITS 0x2000, 0x1
    SETSPR  0x2008, 0
    SETBITS 0x2000, 0x1
    l.jalr  r10
    l.nop
    l.or    r22, r11, r0              # 2 expected after the sync
    # report
    l.movhi r7, hi(msg_a)
    l.ori   r7, r7, lo(msg_a)
    l.jal   uart_puts
    l.nop
    l.or    r3, r20, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_b)
    l.ori   r7, r7, lo(msg_b)
    l.jal   uart_puts
    l.nop
    l.or    r3, r21, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_c)
    l.ori   r7, r7, lo(msg_c)
    l.jal   uart_puts
    l.nop
    l.or    r3, r22, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

# copy3: r5 = source (three words), r10 = destination. Uses r6, r7.
copy3:
    l.lwz   r6, 0(r5)
    l.sw    0(r10), r6
    l.lwz   r6, 4(r5)
    l.sw    4(r10), r6
    l.lwz   r6, 8(r5)
    l.sw    8(r10), r6
    l.jr    r9
    l.nop

# the two versions of the routine: r11 = 1, then r11 = 2
rout_v1:
    l.ori   r11, r0, 1
    l.jr    r9
    l.nop
rout_v2:
    l.ori   r11, r0, 2
    l.jr    r9
    l.nop

    .section .bytes, "a"
msg_a: .asciz "cache: before the overwrite "
msg_b: .asciz " | after it, no sync "
msg_c: .asciz " | after the sync "
msg_nl: .asciz "\n"
