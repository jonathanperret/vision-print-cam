#!/usr/bin/env python3
"""make_scene.py OUT.pgm|OUT.ppm  writes a 640 x 480 test scene for `vpcemu-rs --scene`: sky, sun, clouds and three
layers of hills (grey as a binary PGM, in colour as a binary PPM). Made up for looking at the stock firmware's
viewfinder in the emulator; nothing to do with any real sensor."""
import math, sys

w, h = 640, 480


def hill(x, base, amp, f, ph):
    return base + amp * math.sin(x * f + ph) + amp * 0.4 * math.sin(x * f * 2.3 + ph * 1.7)


def pixel(x, y):
    """RGB of the scene at (x, y)."""
    t = y / h
    r, g, b = 120 + 60 * t, 170 + 50 * t, 235 - 20 * t  # sky, paler near the horizon
    d = math.hypot(x - 470, y - 110)
    if d < 45:
        r, g, b = 255, 250, 200
    elif d < 75:
        k = (75 - d) / 30
        r, g, b = r + (255 - r) * k * 0.7, g + (240 - g) * k * 0.7, b + (190 - b) * k * 0.4
    c = math.sin(x * 0.03 + math.sin(y * 0.05) * 2) * math.sin(y * 0.04 + x * 0.01)
    if y < 200 and c > 0.55:
        r, g, b = min(255, r + 55), min(255, g + 55), min(255, b + 30)
    m = hill(x, 260, 50, 0.011, 1.0)
    if y > m:
        r, g, b = 110 + (y - m) * 0.1, 135 + (y - m) * 0.1, 160
    h2 = hill(x, 340, 35, 0.017, 3.0)
    if y > h2:
        r, g, b = 60 + (y - h2) * 0.2, 130 + (y - h2) * 0.3, 70
    h3 = hill(x, 420, 25, 0.03, 0.5)
    if y > h3:
        s = 8 * math.sin(x * 0.5 + y * 0.3)
        r, g, b = 40 + s, 95 + (y - h3) * 0.3 + s, 40 + s
    return tuple(max(0, min(255, int(v))) for v in (r, g, b))


out = sys.argv[1]
px = [pixel(x, y) for y in range(h) for x in range(w)]
if out.endswith(".ppm"):
    open(out, "wb").write(b"P6 640 480 255\n" + bytes(v for p in px for v in p))
else:
    open(out, "wb").write(b"P5 640 480 255\n" + bytes(int(0.299 * r + 0.587 * g + 0.114 * b + 0.5) for r, g, b in px))
