# Test 5 (sound): a 200 Hz square wave for 1 s at 8 kHz, per audio.md ("Start", "Playing"). Output: emulator --wav.
import sys; sys.path.insert(0, '/home/user/vision-print-cam/reference-check/tests')
from asm import Asm
a = Asm(0x02000000)
BUF, NS = 0x02300000, 8000
def codec(num, val):   # write number<<24, bit 30, value; wait until bit 31 is 0
    a.li(20, (num << 24) | (1 << 30) | (val & 0xffffff)); a.mtspr(0x915c, 20)
    lbl = 'cw%d' % len(a.items); a.li(24, 1 << 31)
    a.label(lbl); a.mfspr(22, 0x915c); a.andr(23, 22, 24); a.sf(1, 23, 0); a.bf(lbl)
def setbits(spr, val):  # OR
    a.mfspr(22, spr); a.li(25, val); a.w((0x38<<26)|(22<<21)|(22<<16)|(25<<11)|0x4); a.mtspr(spr, 22)
def clrbits(spr, val):
    a.mfspr(22, spr); a.li(25, (~val) & 0xffffffff); a.andr(22, 22, 25); a.mtspr(spr, 22)
# start (audio.md "Start")
clrbits(0x8848, 0x300)
a.mfspr(22, 0x884c); a.li(25, 0x0f000000); a.andr(22, 22, 25); a.li(25, 0x0b000000)
a.w((0x38<<26)|(22<<21)|(22<<16)|(25<<11)|0x0); a.mtspr(0x884c, 22)   # bits 27:24 = b (add of disjoint field)
clrbits(0x8840, (1 << 24) | (1 << 30))                                # open clock gates 24 and 30
setbits(0x886c, 0x0158360f); a.set_spr(0x8870, 0x124)
setbits(0x886c, 0x0158260f); setbits(0x8870, 0x24)
clrbits(0x886c, 0xc0000200); setbits(0x8870, 2); clrbits(0x8870, 0x200); setbits(0x8870, 1)
a.set_spr(0x8874, 0x200); a.set_spr(0x9140, 0x10020)
for i, c in enumerate([0x0034,0x7f98,0xc067, 0x0068,0x7f2d,0xc0cf, 0x00ce,0x7e54,0xc19c, 0x0196,0x7c94,0xc32d, 0x031a,0x78d7,0xc634, 0x0603,0x704f,0xcc06, 0x0a00,0x5eda,0xd3ff, 0x11f1,0x3287,0xe3e2, 0x19a8,0xe37a,0xf350][:27]):
    codec(15, 0x800000 + (i << 18) + c)
codec(10, 0xa014); codec(11, 0x19814); codec(12, 0x19833); codec(13, 0x19833); codec(14, 0x33)
codec(2, 0x80); codec(0, (10 << 4) | 1)   # rate 8000 (code 10), bit 0 on
codec(3, 0x4000)                           # volume
# samples: 200 Hz square wave: 20 samples +0x2000, 20 samples -0x2000 (hi byte 20 / e0)
a.li(10, 0); a.li(11, BUF); a.li(13, 0); a.li(14, 0x20); a.li(9, 0xe0)
a.label('smp'); a.sb(0, 11, 0); a.sb(1, 11, 14); a.addi(11, 11, 2); a.addi(10, 10, 1); a.addi(13, 13, 1)
a.li(15, 20); a.sf(0, 13, 15); a.bnf('nosw')
a.li(13, 0); a.add(12, 14, 0); a.add(14, 9, 0); a.add(9, 12, 0)
a.label('nosw'); a.li(15, NS); a.sf(4, 10, 15); a.bf('smp')
# amplifier on (low byte of 0x8874 = bb), clear bit 8 of 0x8870, DMA setup, go
a.mfspr(22, 0x8874); a.li(25, 0xffffff00); a.andr(22, 22, 25); a.li(25, 0xbb); a.w((0x38<<26)|(22<<21)|(22<<16)|(25<<11)|0x4); a.mtspr(0x8874, 22)
clrbits(0x8870, 0x100)
a.set_spr(0x9140, 0x202c); a.set_spr(0x914c, 7)
a.set_spr(0x9148, BUF); a.set_spr(0x9144, NS // 2 - 1); a.set_spr(0x9158, NS)
a.set_spr(0x914c, 8)
a.label('play'); a.set_spr(0x880c, 0x00050007); a.mfspr(22, 0x9158); a.li(24, 0); a.sf(1, 22, 24); a.bf('play')   # wait until samples left = 0 (bounded by the run)
a.label('end'); a.set_spr(0x880c, 0x00050007); a.j('end'); a.nop()
open(sys.argv[1], 'wb').write(a.bytes())
print('words', len(a.bytes()) // 4)
