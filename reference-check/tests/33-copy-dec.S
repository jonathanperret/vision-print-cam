# The memory copy channels at 0x8900, 0x8910 and 0x8920 (copy.md, "Memory copy"; registers
# 8900/8904/8908/890c for channel 0, +0x10 per channel as registers.md gives them). Each
# channel copies 256 bytes of its own pattern from RAM to RAM. Then channel 0 copies from
# the BootROM (copy.md: "they cannot read the BootROM"; memory-map.md says the same).
# Channel steps (copy.md): 8 acknowledge, 1 on; source +4; destination +8; bytes - 1 at +c
# (starts it); wait for bit 1 of the control; then 8 again (the BootROM does that).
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
    SETBITS 0x1800, 0x1               # data cache on, so that cleaning and dropping matter

    # sources at 0x02110000 + n * 0x1000 (pattern (i + 0x40 n) & 0xff); destinations at
    # 0x02114000 + n * 0x1000, filled with 0xee; then cleaned from the cache
    l.ori   r20, r0, 0                # n
1:  l.movhi r10, 0x0211
    l.slli  r11, r20, 12
    l.add   r10, r10, r11             # source of n: 0x02110000 + n * 0x1000 (fits 16 bits shifted)
    l.ori   r12, r0, 0                # i
2:  l.slli  r13, r20, 6
    l.add   r13, r13, r12
    l.sb    0(r10), r13
    l.addi  r10, r10, 1
    l.addi  r12, r12, 1
    l.sfltui r12, 256
    l.bf    2b
    l.nop
    l.addi  r20, r20, 1
    l.sfltui r20, 3
    l.bf    1b
    l.nop
    l.ori   r20, r0, 0
3:  l.movhi r10, 0x0211
    l.slli  r11, r20, 12
    l.add   r10, r10, r11
    l.addi  r10, r10, 0x4000          # the destination of n
    l.ori   r12, r0, 0
4:  l.ori   r13, r0, 0xee
    l.sb    0(r10), r13
    l.addi  r10, r10, 1
    l.addi  r12, r12, 1
    l.sfltui r12, 256
    l.bf    4b
    l.nop
    l.addi  r20, r20, 1
    l.sfltui r20, 3
    l.bf    3b
    l.nop
    # clean the sources (16 lines each) and the destinations
    l.ori   r20, r0, 0
5:  l.slli  r21, r20, 12
    l.movhi r4, 0x0211
    l.add   r4, r4, r21
    l.ori   r5, r0, 15                # 256 bytes = 16 lines
    l.mtspr r0, r5, 0x181c
    l.mtspr r0, r4, 0x180c
    l.addi  r20, r20, 1
    l.sfltui r20, 3
    l.bf    5b
    l.nop
    l.ori   r20, r0, 0
6:  l.slli  r21, r20, 12
    l.movhi r4, 0x0211
    l.add   r4, r4, r21
    l.addi  r4, r4, 0x4000
    l.ori   r5, r0, 15                # 256 bytes = 16 lines
    l.mtspr r0, r5, 0x181c
    l.mtspr r0, r4, 0x180c
    l.addi  r20, r20, 1
    l.sfltui r20, 3
    l.bf    6b
    l.nop

    # the three channels, one after the other: 256 bytes each, then drop the destination
    l.ori   r20, r0, 0                # n
7:  l.slli  r21, r20, 3               # MISTAKE: 10 n read as decimal
    l.slli  r22, r20, 1
    l.add   r21, r21, r22
    l.ori   r3, r0, 0x8900
    l.add   r3, r3, r21               # 0x8900 + 0x10 n
    l.slli  r4, r20, 12
    l.movhi r5, 0x0211
    l.add   r4, r4, r5                # source
    l.addi  r5, r4, 0x4000            # destination
    l.ori   r6, r0, 255               # bytes - 1
    l.jal   copy_chan
    l.nop
    l.sfeqi r11, 0
    l.bf    8f
    l.nop
    l.movhi r7, hi(msg_to)
    l.ori   r7, r7, lo(msg_to)
    l.jal   uart_puts
    l.nop
    l.or    r3, r20, r0
    l.jal   uart_hex
    l.nop
    l.j     9f
    l.nop
8:  # drop the destination of n, then count the wrong bytes
    l.slli  r21, r20, 12
    l.movhi r4, 0x0211
    l.add   r4, r4, r21
    l.addi  r4, r4, 0x4000
    l.ori   r5, r0, 15
    l.mtspr r0, r5, 0x181c
    l.mtspr r0, r4, 0x1814
    l.ori   r22, r0, 0                # wrong count
    l.ori   r23, r0, 0                # i
    l.slli  r24, r20, 6               # the expected pattern: (i + 0x40 n) & 0xff
10: l.add   r25, r24, r23
    l.andi  r25, r25, 0xff
    l.add   r26, r4, r23
    l.lbz   r27, 0(r26)
    l.sfeq  r27, r25
    l.bf    11f
    l.nop
    l.addi  r22, r22, 1
11: l.addi  r23, r23, 1
    l.sfltui r23, 256
    l.bf    10b
    l.nop
    l.movhi r7, hi(msg_ch)
    l.ori   r7, r7, lo(msg_ch)
    l.jal   uart_puts
    l.nop
    l.or    r3, r20, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_wrong)
    l.ori   r7, r7, lo(msg_wrong)
    l.jal   uart_puts
    l.nop
    l.or    r3, r22, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
9:  l.addi  r20, r20, 1
    l.sfltui r20, 3
    l.bf    7b
    l.nop

    # the BootROM as the source (channel 0), 256 bytes to 0x02118000, prefilled with 0xee
    l.movhi r10, 0x0211
    l.ori   r10, r10, 0x8000
    l.ori   r12, r0, 256
12: l.ori   r13, r0, 0xee
    l.sb    0(r10), r13
    l.addi  r10, r10, 1
    l.addi  r12, r12, -1
    l.sfnei r12, 0
    l.bf    12b
    l.nop
    l.ori   r4, r0, 15
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0211
    l.ori   r4, r4, 0x8000
    l.mtspr r0, r4, 0x180c
    l.ori   r3, r0, 0x8900
    l.movhi r4, 0x0010                # 0x00100000: the BootROM
    l.ori   r5, r0, 0
    l.movhi r5, 0x0211
    l.ori   r5, r5, 0x8000
    l.ori   r6, r0, 255
    l.jal   copy_chan
    l.nop
    l.ori   r4, r0, 15
    l.mtspr r0, r4, 0x181c
    l.movhi r4, 0x0211
    l.ori   r4, r4, 0x8000
    l.mtspr r0, r4, 0x1814
    l.movhi r10, 0x0211
    l.ori   r10, r10, 0x8000
    l.lbz   r3, 0(r10)
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_rom)
    l.ori   r7, r7, lo(msg_rom)
    l.jal   uart_puts
    l.nop
    l.ori   r7, r0, 0                 # r7 = the number of bytes not 0xee
    l.ori   r12, r0, 0
    l.movhi r10, 0x0211
    l.ori   r10, r10, 0x8000
13: l.lbz   r13, 0(r10)
    l.sfeqi r13, 0xee
    l.bf    14f
    l.nop
    l.addi  r7, r7, 1
14: l.addi  r10, r10, 1
    l.addi  r12, r12, 1
    l.sfltui r12, 256
    l.bf    13b
    l.nop
    l.or    r3, r7, r0
    l.jal   uart_hex
    l.nop
    l.movhi r7, hi(msg_nl)
    l.ori   r7, r7, lo(msg_nl)
    l.jal   uart_puts
    l.nop
hang:
    l.j     hang
    l.nop

# copy_chan: r3 = the channel's base register, r4 = source, r5 = destination, r6 = bytes - 1.
# Returns r11 = 0 when done, 1 when the channel did not finish (about 0.1 s). Uses r7, r8.
copy_chan:
    l.ori   r7, r0, 8
    l.mtspr r3, r7, 0                 # acknowledge
    l.ori   r7, r0, 1
    l.mtspr r3, r7, 0                 # on
    l.mtspr r3, r4, 4                 # source
    l.mtspr r3, r5, 8                 # destination
    l.mtspr r3, r6, 0xc               # bytes - 1: it goes
    l.movhi r8, 0x0010
1:  l.mfspr r7, r3, 0
    l.andi  r7, r7, 2
    l.sfnei r7, 0
    l.bf    2f
    l.nop
    l.addi  r8, r8, -1
    l.sfnei r8, 0
    l.bf    1b
    l.nop
    l.ori   r11, r0, 1
    l.jr    r9
    l.nop
2:  l.ori   r7, r0, 8
    l.mtspr r3, r7, 0                 # acknowledge, as the BootROM does
    l.ori   r11, r0, 0
    l.jr    r9
    l.nop

    .section .bytes, "a"
msg_1: .asciz "copy: patterns made, cleaned\n"
msg_to: .asciz "copy: channel timed out, n = "
msg_ch: .asciz "copy: channel "
msg_wrong: .asciz " bytes wrong of 256: "
msg_rom: .asciz " = first byte from the BootROM; bytes not 0xee after the copy: "
msg_nl: .asciz "\n"
    .balign 4
