#!/usr/bin/env python3
"""montage.py OUT.png COLUMNS IN.png...  puts the emulator's screenshots side by side (8-bit RGB/RGBA PNGs without
interlacing, which is what vpcemu-rs writes; no packages needed)."""
import struct, sys, zlib


def read(path):
    d = open(path, "rb").read()
    i, idat = 8, b""
    while i < len(d):
        n, t = struct.unpack(">I4s", d[i:i + 8])
        body = d[i + 8:i + 8 + n]
        if t == b"IHDR":
            w, h, depth, ctype, _, _, il = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and ctype in (2, 6) and il == 0, "unsupported PNG"
        elif t == b"IDAT":
            idat += body
        i += 12 + n
    bpp = 3 if ctype == 2 else 4
    raw = zlib.decompress(idat)
    rows, prev, o = [], bytearray(w * bpp), 0
    for _ in range(h):
        f = raw[o]; line = bytearray(raw[o + 1:o + 1 + w * bpp]); o += 1 + w * bpp
        for x in range(len(line)):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1: line[x] = (line[x] + a) & 255
            elif f == 2: line[x] = (line[x] + b) & 255
            elif f == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line)); prev = line
    if bpp == 4:
        rows = [bytes(v for i, v in enumerate(r) if i % 4 != 3) for r in rows]
    return w, h, rows


def write(path, w, h, rows):
    raw = b"".join(b"\0" + r for r in rows)
    def ch(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b""))


out, cols, files = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
imgs = [read(f) for f in files]
w, h = imgs[0][0], imgs[0][1]
pad = 4
nrows = (len(imgs) + cols - 1) // cols
W, H = cols * (w + pad) + pad, nrows * (h + pad) + pad
canvas = [bytearray(b"\x30\x30\x30" * W) for _ in range(H)]
for k, (iw, ih, rows) in enumerate(imgs):
    ox, oy = pad + (k % cols) * (w + pad), pad + (k // cols) * (h + pad)
    for y in range(min(ih, h)):
        canvas[oy + y][ox * 3:(ox + min(iw, w)) * 3] = rows[y][:min(iw, w) * 3]
write(out, W, H, [bytes(r) for r in canvas])
