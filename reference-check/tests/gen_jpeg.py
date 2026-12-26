#!/usr/bin/env python3
"""Test data for jpeg.S: a JPEG made by Pillow (baseline, 4:2:0, the standard Huffman tables), its
tables laid out as docs/hardware/soc/jpeg.md says (decode: 796 bytes at 0x66400), and the encoder's
tables (at 0x66000, codes at 0x66800/0x66c00) from the same Huffman tables."""
import io, struct
from PIL import Image, ImageDraw

im = Image.new("RGB", (320, 240), (30, 30, 90))
d = ImageDraw.Draw(im)
d.rectangle([20, 20, 150, 110], fill=(230, 40, 40))
d.ellipse([160, 80, 300, 220], fill=(40, 210, 80))
d.rectangle([40, 150, 120, 220], fill=(250, 250, 250))
b = io.BytesIO()
im.save(b, "JPEG", quality=85, subsampling=2)
j = b.getvalue()

q, h, p = {}, {}, 2
while True:
    m, n = j[p + 1], struct.unpack(">H", j[p + 2:p + 4])[0]
    seg = j[p + 4:p + 2 + n]
    p += 2 + n
    if m == 0xDB:
        while seg:
            q[seg[0] & 15] = seg[1:65]; seg = seg[65:]
    if m == 0xC4:
        while seg:
            c = sum(seg[1:17]); h[seg[0]] = (seg[1:17], seg[17:17 + c]); seg = seg[17 + c:]
    if m == 0xDA:
        break
coded = p                                  # first byte after the scan's header
order = [h[0x00], h[0x01], h[0x10], h[0x11]]

t = bytearray(796)
t[0:64], t[64:128] = q[0], q[1]
for i, (counts, syms) in enumerate(order):
    code = total = 0
    for l in range(16):
        struct.pack_into("<H", t, 256 + 32 * i + 2 * l, code & 0xFFFF)
        t[384 + 16 * i + l] = total
        total += counts[l]
        code = (code + counts[l]) * 2
    off = [448, 460, 472, 634][i]
    t[off:off + len(syms)] = syms

e = bytearray(588)
e[0:64], e[64:128] = q[0], q[1]
for i, (counts, syms) in enumerate(order):
    e[128 + 16 * i:144 + 16 * i] = counts
    off = [192, 220, 248, 426][i]
    e[off:off + len(syms)] = syms

def codes(counts, syms, size):
    out = [0] * size
    code = k = 0
    for l in range(1, 17):
        for _ in range(counts[l - 1]):
            out[syms[k]] = ((l - 1) << 12 | (code & 0xFFF)) & 0xFFFF   # ASSUMED: 12 bits of the code
            code += 1; k += 1
        code <<= 1
    return struct.pack("<%dH" % size, *out)

ac0, ac1 = codes(*order[2], 256), codes(*order[3], 256)
dc0, dc1 = codes(*order[0], 16), codes(*order[1], 16)

open("build/dec_tables.bin", "wb").write(t)
open("build/enc_tables.bin", "wb").write(e)
open("build/enc_codes.bin", "wb").write(ac0 + ac1 + dc0 + dc1)
open("build/test.jpg", "wb").write(j)
open("build/test_ref.png", "wb").write(b"") ; im.save("build/test_ref.png")
open("jpeg_data.inc", "w").write(
    f"    .equ CODED, {coded}\n    .equ JLEN, {len(j)}\n")
