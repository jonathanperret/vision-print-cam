# Test 2 (partial: no screen yet): timer 2 interrupt at 1 kHz, line 2 to vector 0x50, handler counts ticks in RAM.
# Per timers.md ("A regular interrupt") and interrupts.md. Output: counter at 0x02380000 (word).
import sys; sys.path.insert(0, '/home/user/vision-print-cam/reference-check/tests')
from asm import Asm
CNT, HANDLER = 0x02380000, 0x02000100
a = Asm(0x02000000)
def setbits(spr, val):
    a.mfspr(22, spr); a.li(25, val); a.w((0x38<<26)|(22<<21)|(22<<16)|(25<<11)|0x4); a.mtspr(spr, 22)
a.li(1, 0x02390000)                              # stack for the handler
a.li(26, CNT); a.li(27, 0); a.sw(0, 26, 27)       # counter = 0 (RAM starts with noise)
setbits(0x8840, 0)                               # (clock gates of timer 2 = bit 12)
a.mfspr(22, 0x8840); a.li(25, ~(1 << 12) & 0xffffffff); a.andr(22, 22, 25); a.mtspr(0x8840, 22)   # clear bit 12: open timer 2 clock
a.set_spr(0x9828, 1124)                          # period: 144e6 / 1000 / 128 - 1
a.set_spr(0x9820, 0x3809)                        # divider 128, count (bit 0 and bit 3 with the divider)
a.set_spr(0x9824, 0)
a.set_spr(0x4800, 1 << 2)                        # line 2 on
a.set_spr(0x4804, 0)                             # line 2 to vector 0x50
# vector 0x50 (on-chip RAM): jump to the handler; the handler lives in PSRAM
a.set_spr(0x9820, 0x3809)
a.li(20, 0)
a.li(21, 0)
# jump to vector stub: write words at 0x50 and 0x54 with a store (sw) -- done by the loop below
a.li(10, 0x50); a.li(11, 0x00000000)
# enable: SR bit 14 (vector base in 0x50) and bit 1 (vector 0x50 let in)
setbits(0x18, (1 << 14) | (1 << 1))
a.li(16, 0)
a.label('main')
a.set_spr(0x880c, 0x00050007)
a.li(26, CNT); a.lwz(27, 26, 0)
a.li(24, 1000); a.sf(4, 27, 24); a.bf('main')   # until 1000 ticks
a.label('end'); a.j('end'); a.nop()
# handler at PSRAM HANDLER: save r20, r21; count; ack timer 2 status (bit 5); restore; rfe
a.org = None
while a.pc() < HANDLER: a.nop()
a.addi(1, 1, -8); a.sw(0, 1, 20); a.sw(4, 1, 21)
a.li(20, CNT); a.lwz(21, 20, 0); a.addi(21, 21, 1); a.sw(0, 20, 21)
a.set_spr(0x98b0, 1 << 5)
a.lwz(20, 1, 0); a.lwz(21, 1, 4); a.addi(1, 1, 8)
a.w(0x24000000)                                    # l.rfe
open(sys.argv[1], 'wb').write(a.bytes())
print('words', len(a.bytes()) // 4)
