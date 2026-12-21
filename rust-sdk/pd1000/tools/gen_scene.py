#!/usr/bin/env python3
"""Synthetic 640 x 480 grey scenes for the emulator's capture block (vpcemu-rs --scene FILE). Host only, deterministic.

    python3 tools/gen_scene.py busy OUT.pgm     a desk-like scene: soft light, boxes, cables, a striped board (edges around the reticle)
    python3 tools/gen_scene.py blank OUT.pgm    an even grey wall: nothing for the scan to find
"""
import math, random, sys

W, H = 640, 480

def busy():
    rnd = random.Random(1000)
    img = [[int(90 + 60 * x / W + 30 * y / H) for x in range(W)] for y in range(H)]
    def rect(x0, y0, x1, y1, v):
        for y in range(max(0, y0), min(H, y1)):
            row = img[y]
            for x in range(max(0, x0), min(W, x1)):
                row[x] = v
    for _ in range(14):     # boxes
        x, y = rnd.randrange(W), rnd.randrange(H)
        rect(x, y, x + rnd.randrange(30, 160), y + rnd.randrange(20, 120), rnd.randrange(20, 235))
    for _ in range(9):      # cables: thick sine curves
        y0, a, f, ph, v = rnd.randrange(H), rnd.randrange(10, 60), rnd.uniform(0.005, 0.03), rnd.uniform(0, 6.3), rnd.choice((15, 240))
        for x in range(W):
            yc = int(y0 + a * math.sin(f * x + ph))
            for y in range(yc - 3, yc + 4):
                if 0 <= y < H: img[y][x] = v
    for y in range(200, 300):   # a striped board where the reticle starts (middle of the picture)
        for x in range(240, 420):
            img[y][x] = 230 if (x // 6 + y // 9) % 2 else 35
    for y in range(H):      # sensor noise
        row = img[y]
        for x in range(W):
            row[x] = max(0, min(255, row[x] + rnd.randrange(-6, 7)))
    return img

def blank():
    return [[128] * W for _ in range(H)]

if __name__ == '__main__':
    if len(sys.argv) != 3 or sys.argv[1] not in ('busy', 'blank'): sys.exit(__doc__)
    img = {'busy': busy, 'blank': blank}[sys.argv[1]]()
    with open(sys.argv[2], 'wb') as f:
        f.write(b'P5\n%d %d\n255\n' % (W, H) + bytes(v for row in img for v in row))
