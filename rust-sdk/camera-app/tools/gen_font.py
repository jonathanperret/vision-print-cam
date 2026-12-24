#!/usr/bin/env python3
"""Write ../src/font.rs: four sizes of DejaVu Sans (the largest for the clock's figures only), smoothed, 2 bits a pixel: ASCII and the accented letters the four languages use.
    python3 tools/gen_font.py DejaVuSans.ttf DejaVuSans-Bold.ttf        needs Pillow; run it only to change sizes or characters
DejaVu's licence (Bitstream Vera's, permissive) is in ../LICENSE-DejaVu."""
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

CHARS = ''.join(map(chr, range(32, 127))) + '°ÀÂÄÇÈÉÊËÎÏÔÖÙÛÜßàâäçèéêëîïôöùûü'
regular, bold = sys.argv[1], sys.argv[2]
out = ['//! Made by ../tools/gen_font.py from DejaVu Sans (see ../LICENSE-DejaVu). Coverage 0..3, four pixels a byte, rows padded to a byte.',
       'pub struct Glyph { pub c: u16, pub at: u16, pub w: u8, pub h: u8, pub x: i8, pub y: i8, pub advance: u8 }',
       "pub struct Font { pub glyphs: &'static [Glyph], pub bits: &'static [u8] }"]
for name, path, size in (('SMALL', bold, 12), ('TEXT', regular, 16), ('BIG', bold, 20), ('HUGE', bold, 68)):
    font = ImageFont.truetype(path, size)
    glyphs, bits = [], []
    # the clock's figures only
    for c in (CHARS if name != 'HUGE' else '-0123456789:'):
        x0, y0, x1, y1 = font.getbbox(c)
        w, h = max(0, x1 - x0), max(0, y1 - y0)
        glyphs.append(f'Glyph {{ c: {ord(c)}, at: {len(bits)}, w: {w}, h: {h}, x: {x0}, y: {y0}, advance: {round(font.getlength(c))} }}')
        if w and h:
            im = Image.new('L', (w, h))
            ImageDraw.Draw(im).text((-x0, -y0), c, font=font, fill=255)
            for y in range(h):
                row = [(im.getpixel((x, y)) * 3 + 127) // 255 for x in range(w)] + [0, 0, 0]
                bits += [row[x] | row[x + 1] << 2 | row[x + 2] << 4 | row[x + 3] << 6 for x in range(0, w, 4)]
    assert len(bits) < 65536
    out.append(f'pub static {name}: Font = Font {{ glyphs: &[\n    ' + ',\n    '.join(glyphs) + f'],\n    bits: &{bits} }};')
Path(__file__).resolve().parent.parent.joinpath('src/font.rs').write_text('\n'.join(out) + '\n')
