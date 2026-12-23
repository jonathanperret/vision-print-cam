#!/usr/bin/env python3
"""Host side of photo-print's picture path: test pictures, a Python model of photo.c, PNG writing. Host only.

    python3 photo_tools.py card OUT.pgm                 the test card (640 x 480 grey): arrow pointing up, TOP, L and R, a grey wedge
    python3 photo_tools.py dark OUT.pgm                 an all-black picture (a covered lens)
    python3 photo_tools.py frompng IN.png OUT.pgm       a picture (8-bit RGB or grey PNG, any size) as a 640 x 480 grey PGM (nearest)
    python3 photo_tools.py model IN.pgm OUT.raw         what photo.c must make of it: the 512 x 384 print buffer (row k = dot k,
                                                        column t = line t), from a 640 x 480 grey frame (the luma plane the capture delivers)
    python3 photo_tools.py compare A.raw B.raw          byte comparison of two print buffers
    python3 photo_tools.py show BUF.raw OUT.png         a print buffer drawn as the picture (row k at the top = dot k, column t = line t)
    python3 photo_tools.py strip BUF.raw OUT.png        the same as the paper strip comes out (first line on top, dot 383 at the left: the
                                                        orientation in which printer4's HELLO read correctly, and the emulator's --paper)

The model is written from the stock code independently of photo.c (stock 0x0204ba54 and 0x02049cfc..0x02049d34, see photo.c), so the
emulator run's dumped buffer equal to the model's is a check of photo.c.
"""
import re, struct, sys, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
CW, CH = 640, 480           # capture
PW, PH = 512, 384           # print buffer: lines, dots


def png(path, rows, scale=1):
    """rows: list of lists of 0..255 grey values (or (r, g, b) tuples); 8-bit PNG"""
    rgb = isinstance(rows[0][0], tuple)
    raw = bytearray()
    for row in rows:
        line = b''.join((bytes(px) if rgb else bytes([px])) * scale for px in row)
        raw += (b'\x00' + line) * scale
    def chunk(tag, data): return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)
    head = struct.pack('>IIBBBBB', len(rows[0]) * scale, len(rows) * scale, 8, 2 if rgb else 0, 0, 0, 0)
    Path(path).write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', head) + chunk(b'IDAT', zlib.compress(bytes(raw), 9)) + chunk(b'IEND', b''))


def read_png_grey(path):
    """8-bit non-interlaced PNG (grey, RGB or RGBA) -> (w, h, list of rows of grey values)"""
    data = Path(path).read_bytes()
    pos, idat, w = 8, b'', None
    while pos < len(data):
        n, tag = struct.unpack('>I4s', data[pos:pos + 8]); body = data[pos + 8:pos + 8 + n]; pos += 12 + n
        if tag == b'IHDR': w, h, depth, ctype, _, _, inter = struct.unpack('>IIBBBBB', body)
        elif tag == b'IDAT': idat += body
    assert depth == 8 and inter == 0 and ctype in (0, 2, 6), 'unsupported PNG'
    bpp = {0: 1, 2: 3, 6: 4}[ctype]
    raw = zlib.decompress(idat); stride = w * bpp
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        f = raw[i]; line = bytearray(raw[i + 1:i + 1 + stride]); i += 1 + stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0; b = prev[x]; c = prev[x - bpp] if x >= bpp else 0
            if f == 1: line[x] = (line[x] + a) & 255
            elif f == 2: line[x] = (line[x] + b) & 255
            elif f == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c; pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        rows.append([line[x * bpp] if bpp == 1 else (299 * line[x * bpp] + 587 * line[x * bpp + 1] + 114 * line[x * bpp + 2]) // 1000 for x in range(w)])
    return w, h, rows


def write_pgm(path, rows):
    Path(path).write_bytes(b'P5 %d %d 255\n' % (len(rows[0]), len(rows)) + b''.join(bytes(r) for r in rows))


def read_pgm(path):
    data = Path(path).read_bytes()
    m = re.match(rb'P5\s+(\d+)\s+(\d+)\s+255\s', data)
    w, h = int(m.group(1)), int(m.group(2)); body = data[m.end():]
    return [list(body[y * w:(y + 1) * w]) for y in range(h)]


def font():
    text = (HERE / 'font.inc').read_text()
    glyphs = re.findall(r'\{([^}]*)\}', text.split('*/', 1)[1])
    return [[int(x, 16) for x in g.split(',')] for g in glyphs]


def card():
    """640 x 480: white, 6-pixel black frame; an arrow pointing up on the left; TOP at the top in the middle; L at the left edge and R at
    the right edge, half-way down; a 6-step grey wedge along the bottom, dark at the left"""
    img = [[235] * CW for _ in range(CH)]
    def box(x0, y0, x1, y1, v):
        for y in range(max(0, y0), min(CH, y1)):
            for x in range(max(0, x0), min(CW, x1)): img[y][x] = v
    box(0, 0, CW, 6, 16); box(0, CH - 6, CW, CH, 16); box(0, 0, 6, CH, 16); box(CW - 6, 0, CW, CH, 16)
    # arrow: shaft x 100..140, y 160..360; head a triangle from y 60 (tip) to 160, half-width 90 at its base
    box(100, 160, 140, 360, 16)
    for y in range(60, 160):
        half = (y - 60) * 90 // 100
        box(120 - half, y, 120 + half, y + 1, 16)
    f = font()
    def text(s, x0, y0, scale):
        for i, ch in enumerate(s):
            g = f[ord(ch) - 0x20]
            for x in range(5):
                for y in range(7):
                    if g[x] >> y & 1: box(x0 + (6 * i + x) * scale, y0 + y * scale, x0 + (6 * i + x + 1) * scale, y0 + (y + 1) * scale, 16)
    text('TOP', 250, 40, 14)
    text('L', 30, 200, 10)
    text('R', CW - 30 - 50, 200, 10)
    for i, v in enumerate((16, 60, 100, 140, 180, 220)):
        box(200 + 60 * i, 380, 200 + 60 * (i + 1), 440, v)
    return img


def scale_4_5(src):
    out = [[0] * PW for _ in range(PH)]
    for k in range(PH):
        sy = k * 320 + 32; y0, fy = sy >> 8, sy & 255
        r0, r1 = src[y0], src[y0 + 1]
        for t in range(PW):
            sx = t * 320 + 32; x0, fx = sx >> 8, sx & 255
            top = r0[x0] * (256 - fx) + r0[x0 + 1] * fx
            bottom = r1[x0] * (256 - fx) + r1[x0 + 1] * fx
            out[k][t] = (top * (256 - fy) + bottom * fy + 32768) >> 16
    return out


def stock_stretch(buf):
    """stock 0x0204ba54 on a list of rows, in place; 32-bit arithmetic as the CPU does it"""
    M = 0xffffffff
    flat = [v for row in buf for v in row]; n = len(flat)
    hist = [0] * 64
    for v in flat: hist[v >> 2] += 1
    cut = (2 * n) // 100
    low, s = 255, 0
    for i in range(64):
        s += hist[i]
        if s > cut: low = (4 * i) & 0xfc; break
    high, s = 0, 0
    for i in range(63, -1, -1):
        s += hist[i]
        if s > cut: high = (4 * i + 3) & 0xff; break
    rng = (high - low) & M or 1
    signed = lambda x: x - (1 << 32) if x & 0x80000000 else x
    off, half = ((rng + 5) & M) // 10, rng >> 1
    for row in buf:
        for i, p in enumerate(row):
            v = signed((p - low + off) & M)
            if v < 0: v = 0
            elif v > signed(rng): v = signed(rng)
            o = (((v & M) * 215 + half) & M) // rng + 20
            o &= M
            row[i] = 20 if o <= 19 else 235 if o > 235 else o
    return low, high


def model(rows):
    src = rows if (len(rows), len(rows[0])) == (CH, CW) else [[rows[y * len(rows) // CH][x * len(rows[0]) // CW] for x in range(CW)] for y in range(CH)]
    buf = scale_4_5(src)
    lo, hi = stock_stretch(buf)
    return buf, lo, hi


def passes(v): return 0 if v > 248 else 32 - (v + 7) // 8


if __name__ == '__main__':
    a = sys.argv[1:]
    if a[:1] == ['card'] and len(a) == 2: write_pgm(a[1], card())
    elif a[:1] == ['dark'] and len(a) == 2: write_pgm(a[1], [[0] * CW for _ in range(CH)])
    elif a[:1] == ['frompng'] and len(a) == 3:
        w, h, rows = read_png_grey(a[1])
        write_pgm(a[2], [[rows[y * h // CH][x * w // CW] for x in range(CW)] for y in range(CH)])
    elif a[:1] == ['model'] and len(a) == 3:
        buf, lo, hi = model(read_pgm(a[1]))
        Path(a[2]).write_bytes(b''.join(bytes(r) for r in buf))
        heated = sum(passes(v) for r in buf for v in r)
        print('model: stretch bounds %d..%d; %d of %d dot-passes heated = %.1f %%' % (lo, hi, heated, PW * PH * 32, 100 * heated / (PW * PH * 32)))
    elif a[:1] == ['compare'] and len(a) == 3:
        x, y = Path(a[1]).read_bytes(), Path(a[2]).read_bytes()
        diff = sum(1 for p, q in zip(x, y) if p != q) + abs(len(x) - len(y))
        print('compare %s %s: %d bytes, %d differ' % (Path(a[1]).name, Path(a[2]).name, len(x), diff))
        sys.exit(1 if diff else 0)
    elif a[:1] == ['show'] and len(a) == 3:
        b = Path(a[1]).read_bytes()
        png(a[2], [list(b[k * PW:(k + 1) * PW]) for k in range(PH)])
    elif a[:1] == ['strip'] and len(a) == 3:
        b = Path(a[1]).read_bytes()
        png(a[2], [[b[(PH - 1 - x) * PW + t] for x in range(PH)] for t in range(PW)])
    else: sys.exit(__doc__)
