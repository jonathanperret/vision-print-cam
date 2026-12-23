#!/usr/bin/env python3
"""Write ../src/font.rs: three sizes of Aileron Regular (public domain, CC0; the font inside Pillow 10.1 and later), smoothed, 3 bits a pixel.
    python3 tools/gen_font.py        needs Pillow; run it only to change sizes or characters"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
ASCII = ''.join(map(chr, range(32, 127)))
out = ['//! Made by ../tools/gen_font.py from Aileron Regular (CC0). Coverage 0..7, two pixels a byte, rows padded to a byte.',
       'pub struct Glyph { pub at: u16, pub w: u8, pub h: u8, pub x: i8, pub y: i8, pub advance: u8 }',
       'pub struct Font { pub first: u8, pub glyphs: &\'static [Glyph], pub bits: &\'static [u8] }']
for name, size, chars in (('SMALL', 13, ASCII), ('NAME', 20, ASCII), ('BIG', 27, ASCII[16:59])):
    font = ImageFont.load_default(size)
    glyphs, bits = [], []
    for c in chars:
        x0, y0, x1, y1 = font.getbbox(c)
        w, h = max(0, x1 - x0), max(0, y1 - y0)
        glyphs.append(f'Glyph {{ at: {len(bits)}, w: {w}, h: {h}, x: {x0}, y: {y0}, advance: {round(font.getlength(c))} }}')
        if w and h:
            im = Image.new('L', (w, h)); ImageDraw.Draw(im).text((-x0, -y0), c, font=font, fill=255)
            for y in range(h):
                row = [(im.getpixel((x, y)) * 7 + 127) // 255 for x in range(w)] + [0]
                bits += [row[x] | row[x + 1] << 4 for x in range(0, w, 2)]
    assert len(bits) < 65536
    out.append(f'pub static {name}: Font = Font {{ first: {ord(chars[0])}, glyphs: &[\n    ' + ',\n    '.join(glyphs) + f'],\n    bits: &{bits} }};')
Path(__file__).resolve().parent.parent.joinpath('src/font.rs').write_text('\n'.join(out) + '\n')
