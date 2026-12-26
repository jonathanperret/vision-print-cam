# Item 4: a program in the flash, started by the BootROM from the header. It loads to on-chip 0x1000 and
# enters there, so no PSRAM is needed. It writes a marker to on-chip 0x3000 and feeds the watchdog.
    .nodelay
    .section .text
    .global _start
_start:
    l.movhi r3, 0xcafe
    l.ori   r3, r3, 0xf00d
    l.movhi r4, 0
    l.ori   r4, r4, 0x3000
    l.sw    0(r4), r3             # marker: 0xcafef00d at on-chip 0x3000
loop:
    l.movhi r3, 0x0005
    l.ori   r3, r3, 0x0005
    l.mtspr r0, r3, 0x880c        # feed the watchdog
    l.j     loop
    l.nop
