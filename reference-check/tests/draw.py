# Test 1: draw a picture (horizontal luma ramp, neutral chroma) in NV21 and send it through the compositor.
import sys; sys.path.insert(0, '/home/user/vision-print-cam/reference-check/tests')
from asm import Asm
LUMA, CHROMA = 0x02100000, 0x02200000
W, H = 320, 240
a = Asm(0x02000000)
# --- draw: luma[y*320+x] = x  (r10 pointer, r11 y, r12 x)
a.li(10, LUMA); a.li(11, 0)
a.label('row'); a.li(12, 0)
a.label('col'); a.sb(0, 10, 12); a.addi(10, 10, 1); a.addi(12, 12, 1)
a.li(13, W); a.sf(4, 12, 13); a.bf('col')
a.addi(11, 11, 1); a.li(13, H); a.sf(4, 11, 13); a.bf('row')
# --- chroma: 0x80 everywhere (neutral), 38400 bytes = 9600 words
a.li(10, CHROMA); a.li(14, 0x80808080); a.li(15, 0)
a.label('chr'); a.sw(0, 10, 14); a.addi(10, 10, 4); a.addi(15, 15, 1)
a.li(13, 9600); a.sf(4, 15, 13); a.bf('chr')
# --- screen controller and compositor, as reference display.md steps 3-8
a.set_spr(0xa804, 0x00809f00)
a.set_spr(0xa800, 0)
a.set_spr(0xc800, 0)
a.set_spr(0xc80c, 0)
a.set_spr(0xc810, 0x00ef013f)          # (h-1)<<16 | w-1
a.set_spr(0xc820, 0x00ef013f)
a.set_spr(0xc824, 0)
a.set_spr(0xc828, LUMA)                # planes: first pixel address
a.set_spr(0xc830, CHROMA)
a.set_spr(0xc82c, 80)                  # stride/4
a.set_spr(0xc834, 80)
a.set_spr(0xc920, 0x10000); a.set_spr(0xc924, 0x10000)
a.set_spr(0xc928, 0x00ef013f); a.set_spr(0xc92c, 0x00ef013f)
a.set_spr(0xc818, 52081)
a.set_spr(0xa840, W); a.set_spr(0xa844, H); a.set_spr(0xa848, W - 1); a.set_spr(0xa84c, H - 1)
a.set_spr(0xa854, 2 * W * H - 1); a.set_spr(0xa85c, 0x02100008)
a.set_spr(0xa868, 0); a.set_spr(0xa86c, 0)
a.set_spr(0xa800, 0x11); a.set_spr(0xc800, 3); a.set_spr(0xa800, 0x13)
# wait: a804 bit31 and bit3 ; then c80c bit0
a.li(24, 0x80000008)
a.label('w1'); a.mfspr(22, 0xa804); a.andr(23, 22, 24); a.sf(0, 23, 24); a.bnf('w1')
a.li(24, 1)
a.label('w2'); a.mfspr(22, 0xc80c); a.andr(23, 22, 24); a.sf(0, 23, 24); a.bnf('w2')
a.set_spr(0xc80c, 0); a.set_spr(0xa804, 0x00800800)
a.label('end'); a.set_spr(0x880c, 0x00050007); a.j('end'); a.nop()
open(sys.argv[1], 'wb').write(a.bytes())
print('words', len(a.bytes()) // 4)
