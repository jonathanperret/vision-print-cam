#!/usr/bin/env python3
"""What the lens sees while the camera sweeps a street of boxes, for the emulator
(vpcemu --scene FILE, --scene-at T:FILE). Host only, deterministic.

    python3 tools/gen_scenes.py DIR SHOTS [right|down] [STEP]

writes DIR/pan-0.pgm ... pan-(SHOTS-1).pgm, grey, 640 x 480, each STEP pixels further (364 to the
right or 268 down by default: 57 and 56 % of a shot) and a few pixels off across the sweep; and
DIR/half-0.pgm ..., half-way to the next."""
import math, random, sys

W, H = 640, 480

def world(w, h):
    """Soft light, boxes, cables and noise."""
    rnd = random.Random(211646)
    light = [100 + 45 * math.sin(x / 700) for x in range(w)]
    img = [bytearray(int(v + 30 * y / h) for v in light) for y in range(h)]
    for _ in range(w * h // 14000):
        x, y, v = rnd.randrange(-60, w), rnd.randrange(-40, h), rnd.randrange(25, 235)
        x1, y1 = min(w, x + rnd.randrange(24, 150)), min(h, y + rnd.randrange(16, 120))
        x = max(0, x)
        for row in img[max(0, y):max(0, y1)]:
            row[x:x1] = bytes([v]) * max(0, x1 - x)
    for _ in range(w * h // 70000):
        x0, y0, v = rnd.randrange(w), rnd.randrange(h), rnd.choice((15, 240))
        a, f = rnd.randrange(10, 50), rnd.uniform(0.01, 0.03)
        for x in range(x0, min(w, x0 + 400)):
            y = int(y0 + a * math.sin(f * x))
            for y in range(max(0, y - 2), min(h, y + 3)):
                img[y][x] = v
    noise = bytes(rnd.randrange(13) for _ in range(w + 4099))
    for y, row in enumerate(img):
        n = noise[y * 37 % 4099:]
        img[y] = bytes(min(255, max(0, v + d - 6)) for v, d in zip(row, n))
    return img

def write(name, img, x, y):
    with open(name, 'wb') as f:
        f.write(b'P5\n%d %d\n255\n' % (W, H) + b''.join(row[x:x + W] for row in img[y:y + H]))

def main():
    if not 3 <= len(sys.argv) <= 5:
        sys.exit(__doc__)
    folder, shots = sys.argv[1], int(sys.argv[2])
    down = sys.argv[3:4] == ['down']
    step = int(sys.argv[4]) if len(sys.argv) > 4 else 268 if down else 364
    along, across = shots * step, 24
    img = world(W + (across if down else along), H + (along if down else across))
    for i in range(shots):
        for name, u in ('pan', i * step), ('half', i * step + step // 2):
            v = (i * 5 + 8) % across
            x, y = (v, u) if down else (u, v)
            write(f'{folder}/{name}-{i}.pgm', img, x, y)

main()
