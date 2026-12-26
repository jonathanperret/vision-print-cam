# Test 1b: as draw.py, plus panel commands as single bytes (screen.md) and the landscape-in-panel-order
# register table of display.md ("A landscape picture in the panel's order").
import sys; sys.path.insert(0, '/home/user/vision-print-cam/reference-check/tests')
from asm import Asm
LUMA, CHROMA = 0x02100000, 0x02200000
W, H = 320, 240
MODE = sys.argv[2]
a = Asm(0x02000000)
a.li(10, LUMA); a.li(11, 0)
a.label('row'); a.li(12, 0)
a.label('col'); a.sb(0, 10, 12); a.addi(10, 10, 1); a.addi(12, 12, 1)
a.li(13, W); a.sf(4, 12, 13); a.bf('col')
a.addi(11, 11, 1); a.li(13, H); a.sf(4, 11, 13); a.bf('row')
a.li(10, CHROMA); a.li(14, 0x80808080); a.li(15, 0)
a.label('chr'); a.sw(0, 10, 14); a.addi(10, 10, 4); a.addi(15, 15, 1)
a.li(13, 9600); a.sf(4, 15, 13); a.bf('chr')
# panel byte helper: PE2 (bit 2 of SPR 0x8010) low = command, high = data; byte via SPR 0xa858; wait bit 31 of a804
def pbyte(v, is_data):
    a.mfspr(22, 0x8010)
    if is_data: a.li(25, 4); a.w((0x38<<26)|(22<<21)|(22<<16)|(25<<11)|0x4)  # or
    else:       a.li(25, 0xfffffffb); a.andr(22, 22, 25)
    a.mtspr(0x8010, 22)
    for _ in range(200): a.nop()
    a.set_spr(0xa858, v & 0xff)
    a.li(24, 0x80000000)
    lbl = 'pb%d' % len(a.items)
    a.label(lbl); a.mfspr(22, 0xa804); a.andr(23, 22, 24); a.sf(0, 23, 24); a.bnf(lbl)
def cmd(c, *data):
    pbyte(c, False)
    for d in data: pbyte(d, True)
def orr(d,x,b): a.w((0x38<<26)|(d<<21)|(x<<16)|(b<<11)|0x4)
def delay(n):
    a.li(26, n); lbl='dl%d' % len(a.items)
    a.label(lbl); a.addi(26, 26, 0xffff); a.sf(1, 26, 0); a.bf(lbl)
def reset_high():  # screen.md set-up 1: bits 1:0 of 886c; clear 8 of 8874; 886c = (old & ~38000400) | 10000400
    a.mfspr(22, 0x886c); a.ori(22, 22, 3); a.mtspr(0x886c, 22)
    a.mfspr(22, 0x8874); a.li(25, 0xFFFFFEFF); a.andr(22, 22, 25); a.mtspr(0x8874, 22)
    a.mfspr(22, 0x886c); a.li(25, 0xC7FFFBFF); a.andr(22, 22, 25); a.li(25, 0x10000400); orr(22, 22, 25); a.mtspr(0x886c, 22)
def reset_low():
    a.mfspr(22, 0x886c); a.li(25, 0xFFFFFBFF); a.andr(22, 22, 25); a.mtspr(0x886c, 22)
    a.mfspr(22, 0x8874); a.li(25, 0x100); orr(22, 22, 25); a.mtspr(0x8874, 22)
reset_high(); delay(800000); reset_low(); delay(1600000); reset_high(); delay(800000)
# panel: out of sleep, memory access control (0x36 = 00), 16-bit pixels, window cols 0..239 rows 0..319, write memory, display on
cmd(0x11); cmd(0x36, 0x00); cmd(0x3a, 0x55)
cmd(0x2a, 0x00, 0x00, 0x00, 0xef); cmd(0x2b, 0x00, 0x00, 0x01, 0x3f); cmd(0x2c)
a.mfspr(22, 0x8010); a.li(25, 4); orr(22, 22, 25); a.mtspr(0x8010, 22)  # PE2 high: data, as display.md step 2
cmd(0x29)
if MODE == 'A':  # display.md 'Sending a frame' steps 3-8, 1:1, 320x240 as in memory
    CFG = dict(c810=0x00ef013f, c820=0x00ef013f, c828=LUMA, c830=CHROMA, c928=0x00ef013f, c92c=0x00ef013f, c818=52081, a840=320, a844=240, a848=319, a84c=239, a854=0x257ff)
else:            # as A but order 0 (bits 10:8 of c818 = 0), landscape window as in the table
    CFG = dict(c810=0x00ef013f, c820=0x00ef013f, c828=LUMA, c830=CHROMA, c928=0x00ef013f, c92c=0x00ef013f, c818=0xC871, a840=320, a844=240, a848=319, a84c=239, a854=0x257ff)
# compositor, as the table in display.md
a.set_spr(0xa804, 0x00809f00); a.set_spr(0xa800, 0); a.set_spr(0xc800, 0); a.set_spr(0xc80c, 0)
a.set_spr(0xc810, CFG['c810']); a.set_spr(0xc820, CFG['c820']); a.set_spr(0xc824, 0)
a.set_spr(0xc828, CFG['c828']); a.set_spr(0xc830, CFG['c830'])
a.set_spr(0xc82c, 80); a.set_spr(0xc834, 80)
a.set_spr(0xc920, 0x10000); a.set_spr(0xc924, 0x10000)
a.set_spr(0xc928, CFG['c928']); a.set_spr(0xc92c, CFG['c92c'])
a.set_spr(0xc818, CFG['c818'])
a.set_spr(0xa840, CFG['a840']); a.set_spr(0xa844, CFG['a844']); a.set_spr(0xa848, CFG['a848']); a.set_spr(0xa84c, CFG['a84c'])
a.set_spr(0xa854, CFG['a854']); a.set_spr(0xa85c, 0x02100008); a.set_spr(0xa868, 0); a.set_spr(0xa86c, 0)
a.set_spr(0xa800, 0x11); a.set_spr(0xc800, 3); a.set_spr(0xa800, 0x13)
a.li(24, 0x80000008)
a.label('w1'); a.mfspr(22, 0xa804); a.andr(23, 22, 24); a.sf(0, 23, 24); a.bnf('w1')
a.li(24, 1)
a.label('w2'); a.mfspr(22, 0xc80c); a.andr(23, 22, 24); a.sf(0, 23, 24); a.bnf('w2')
a.set_spr(0xc80c, 0); a.set_spr(0xa804, 0x00800800)
a.label('end'); a.set_spr(0x880c, 0x00050007); a.j('end'); a.nop()
open(sys.argv[1], 'wb').write(a.bytes())
print('words', len(a.bytes()) // 4)
