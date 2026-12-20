#!/usr/bin/env python3
"""The printer4 test pattern, in the stock print loop's own buffer layout (0x0204ab68), and the PNG writer the checks use. Host only.

    python3 gen_pattern.py            writes pattern.inc (included by printer_stock.c) and emu-out/pattern-intended.png, prints the figures

Layout, as the stock gray print loop 0x0204ab68 reads its buffer (re/mine.dis, read 2026-12-20):
  * one byte per dot, DOTS = 384 rows of LINES bytes: row k = head dot k, column = printed line (the stock loop is called with
    width = lines = 672 for a photo, height = 384, 0x0204bd4c/0x0204bd50 -> 0x0204af90..0x0204afa4 -> r14 = width, r18 = height);
  * a byte is a gray level, 0 = black, 255 = white; pass p (0..31) heats a dot when byte <= 8 * p (table 0x0204abb4..0x0204abcc,
    compare 0x0204ad70), so a byte v is heated in 32 - ceil(v / 8) passes;
  * the stock contrast stretch 0x0204ba54 maps every photo to 20..235 before printing, so a stock photo's darkest dot gets 29 passes
    (v = 20: passes 3..31) and its whitest 2 (v = 235: passes 30, 31). Here black = 20 (never more passes than stock gives its darkest
    dot) and white = 255 (no pass at all: less heat than stock's white).

Pattern (k = dot, t = line; which physical side dot 0 is on is unknown; the stock shifts dot 383 first and dot 0 last):
  border     1 line at the start and 1 at the end (all 384 dots), dots 0-1 and 382-383 on every line
  marker     solid 8 x 8 square at dots 4..11, lines 4..11: marks the dot-0 side of the head
  bars       bars along the paper, lines 12..35, widths 1 2 3 4 6 8 12 16 dots from dot 20
  HELLO      the 5x7 font of font.inc, 4x: glyph columns along the dots (dot 140 up), glyph rows along the lines (10..37). If E and L come
             out mirrored, dot 0 is on the other side from where the glyphs' left is assumed
  wedge      four 20-dot blocks at dots 284..363, lines 12..35: 20, 80, 140, 200 (29, 22, 14, 6 passes)
"""
import re, struct, sys, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
DOTS, LINES = 384, 48
BLACK, WHITE = 20, 255
WEDGE = (20, 80, 140, 200)

def passes(v):
    """number of the 32 passes that heat a dot of gray value v (stock 0x0204ad6c: heated when v <= 8 * p)"""
    return sum(1 for p in range(32) if v <= 8 * p)

def font():
    text = (HERE / 'font.inc').read_text()
    glyphs = re.findall(r'\{([^}]*)\}', text.split('*/', 1)[1])
    return [[int(x, 16) for x in g.split(',')] for g in glyphs]

def pattern():
    """-> list of DOTS rows, each a list of LINES gray values"""
    img = [[WHITE] * LINES for _ in range(DOTS)]
    def box(k0, k1, t0, t1, v):          # inclusive ranges
        for k in range(k0, k1 + 1):
            for t in range(t0, t1 + 1): img[k][t] = v
    box(0, DOTS - 1, 0, 0, BLACK); box(0, DOTS - 1, LINES - 1, LINES - 1, BLACK)
    box(0, 1, 0, LINES - 1, BLACK); box(DOTS - 2, DOTS - 1, 0, LINES - 1, BLACK)
    box(4, 11, 4, 11, BLACK)
    k = 20
    for w in (1, 2, 3, 4, 6, 8, 12, 16):
        box(k, k + w - 1, 12, 35, BLACK); k += w + 5
    assert k <= 136, k
    f = font()
    for i, ch in enumerate('HELLO'):
        g = f[ord(ch) - 0x20]
        for x in range(5):
            for y in range(7):
                if g[x] >> y & 1: box(140 + 24 * i + 4 * x, 140 + 24 * i + 4 * x + 3, 10 + 4 * y, 10 + 4 * y + 3, BLACK)
    for i, v in enumerate(WEDGE): box(284 + 20 * i, 284 + 20 * i + 19, 12, 35, v)
    # First print on the camera (2026-12-20, build 0f0b4f62a0ba6701): the text came out mirrored left to right (owner), so the dots
    # are reversed here: what was drawn at dot k goes to dot 383 - k. The pictures (dot 0 at the left) now show it mirrored.
    return img[::-1]

def figures(img):
    dark = sum(1 for row in img for v in row if v <= 128)
    heated = sum(passes(v) for row in img for v in row)
    worst_line = max(sum(1 for k in range(DOTS) if img[k][t] != WHITE) for t in range(LINES))
    worst_half = max(sum(1 for k in range(h, DOTS, 2) if img[k][t] != WHITE) for t in range(LINES) for h in (0, 1))
    return dict(dark=dark, area=DOTS * LINES, heated=heated, heated_max=DOTS * LINES * 32, worst_line=worst_line, worst_half=worst_half)

def png(path, rows, scale=1):
    """rows: list of lists of 0..255 gray values (or (r, g, b) tuples); 8-bit PNG"""
    rgb = isinstance(rows[0][0], tuple)
    raw = b''
    for row in rows:
        line = b''.join((bytes(px) if rgb else bytes([px])) * scale for px in row)
        raw += (b'\x00' + line) * scale
    def chunk(tag, data): return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)
    head = struct.pack('>IIBBBBB', len(rows[0]) * scale, len(rows) * scale, 8, 2 if rgb else 0, 0, 0, 0)
    Path(path).write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', head) + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))

def as_paper(img):
    """the pattern as it would lie on the paper: one picture row per printed line (line 0 at the top), one column per dot (dot 0 at the
    left; the physical side is unknown)"""
    return [[img[k][t] for k in range(DOTS)] for t in range(LINES)]

if __name__ == '__main__':
    img = pattern()
    out = ['/* printer4 test pattern, written by gen_pattern.py (do not edit): %d rows (dots) of %d bytes (lines), the stock print loop\'s buffer layout */' % (DOTS, LINES)]
    for k in range(DOTS): out.append('    ' + ','.join(str(v) for v in img[k]) + ',')
    (HERE / 'pattern.inc').write_text('\n'.join(out) + '\n')
    (HERE / 'emu-out').mkdir(exist_ok=True)
    png(HERE / 'emu-out' / 'pattern-intended.png', as_paper(img), 2)
    f = figures(img)
    print('pattern: %d of %d pixels dark (%.1f %%); dot-passes heated %d of %d (%.1f %%); most dots in one line %d, in one half-line %d of 192' % (
        f['dark'], f['area'], 100 * f['dark'] / f['area'], f['heated'], f['heated_max'], 100 * f['heated'] / f['heated_max'], f['worst_line'], f['worst_half']))
