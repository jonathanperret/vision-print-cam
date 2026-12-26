# Probe of the data cache's behaviour against a block's write (cpu.md "Caches and DMA"),
# for 42-capture-frame.S's first-picture mistake. The CPU writes AAAAAAAA to 0x02100000
# (its line is changed in the cache); --ram-at puts 11111111 there at 0.2 s, as a block
# would. Then the CPU reads it (A1); the range is written back and dropped (0x1814, A2),
# and read again (A3). Expected from the page: A1 = AAAAAAAA (the stale line), A2 writes
# the line back, A3 = AAAAAAAA as well. The emulator's RAM at the end is read with --dump.
    .nodelay
    .include "vpc.inc"
    .include "ram.inc"
    .include "sj-cache.inc"
    .include "sj-report.inc"
    .section .text
    .global _start
_start:
    BASE_SETUP
    CLOCK_144
    UART_INIT
    l.jal   timer0_start
    l.nop
    RAM_START
    l.movhi r10, 0x0210
    l.movhi r11, 0xaaaa
    l.ori   r11, r11, 0xaaaa
    l.sw    0(r10), r11               # the CPU's write
    l.ori   r3, r0, 300
    l.jal   delay_ms                  # 300 ms: the --ram-at write lands at 0.2 s
    l.nop
    l.lwz   r3, 0(r10)                # A1
    l.movhi r7, hi(msg_a1)
    l.ori   r7, r7, lo(msg_a1)
    l.jal   sj_show
    l.nop
    l.movhi r3, 0x0210
    l.movhi r4, 0
    l.ori   r4, r0, 16
    l.ori   r5, r0, 0x1814
    l.jal   sj_cache
    l.nop
    l.lwz   r3, 0(r10)                # A2
    l.movhi r7, hi(msg_a2)
    l.ori   r7, r7, lo(msg_a2)
    l.jal   sj_show
    l.nop
    l.movhi r7, hi(msg_done)
    l.ori   r7, r7, lo(msg_done)
    l.jal   uart_puts
    l.nop
1:  l.j     1b
    l.nop

    .section .bytes, "a"
msg_a1:   .asciz "A1 read before the drop (stale line?): "
msg_a2:   .asciz "A2 read after write-back and drop: "
msg_done: .asciz "done\n"
    .text
