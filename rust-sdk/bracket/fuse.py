#!/usr/bin/env python3
"""Makes one picture of each burst of the bracket program: exposure fusion (Mertens, Kautz, Van Reeth 2007). Needs numpy and pillow.

    python3 fuse.py FOLDER OUT           FOLDER: the card's HDR folder, B001_0.YUV and so on; OUT/B001.png the comparison, and each picture
    python3 fuse.py --test OUT           the same with a made-up backlit scene, moved between the shots; fails if the fusion is wrong

The comparison: above, the automatic exposure and the fusion; below, the three shots. The fusion takes the steps that a camera program can:
the shots are moved as a whole onto the middle one (whole pixels), each pixel weighs by how far from black and white it is, and
the brightness is mixed in a Laplacian pyramid, the colour with the same weights smoothed.
"""
import sys
from pathlib import Path
import numpy as np
from PIL import Image

W, H = 640, 480


def load(path):
    raw = np.frombuffer(Path(path).read_bytes(), np.uint8)
    assert raw.size == W * H * 3 // 2, f'{path}: {raw.size} bytes'
    return raw[:W * H].reshape(H, W).astype(np.float32), raw[W * H:].reshape(H // 2, W // 2, 2).astype(np.float32)


def rgb(y, vu):
    v, u = (np.repeat(np.repeat(vu[..., i], 2, 0), 2, 1) - 128 for i in (0, 1))
    return np.clip(np.stack([y + 1.402 * v, y - 0.344 * u - 0.714 * v, y + 1.772 * u], -1), 0, 255).astype(np.uint8)


def shift(a, dy, dx):
    """a moved by whole pixels, its edge repeated."""
    h, w = a.shape[:2]
    return a[np.clip(np.arange(h) - dy, 0, h - 1)][:, np.clip(np.arange(w) - dx, 0, w - 1)]


def half(a):
    h, w = a.shape[0] & ~1, a.shape[1] & ~1
    return a[:h, :w].reshape(h // 2, 2, w // 2, 2).mean((1, 3))


def align(a, ref, levels=5):
    """How far to move a onto ref: median threshold bitmaps (Ward 2003), which do not mind the exposure, from coarse to fine."""
    pa, pr = [a], [ref]
    for _ in range(levels - 1):
        pa.append(half(pa[-1])); pr.append(half(pr[-1]))
    dy = dx = 0
    for x, r in zip(pa[::-1], pr[::-1]):
        dy, dx = 2 * dy, 2 * dx
        mx, mr = np.median(x), np.median(r)
        bx, br, ex, er = x > mx, r > mr, abs(x - mx) > 4, abs(r - mr) > 4
        best = None
        for oy in (0, -1, 1):
            for ox in (0, -1, 1):
                ty, tx = dy + oy, dx + ox
                use = shift(ex, ty, tx) & er
                bad = ((shift(bx, ty, tx) ^ br) & use).sum() / max(use.sum(), 1)
                if best is None or bad < best[0]:
                    best = bad, ty, tx
        _, dy, dx = best
    return dy, dx


KERNEL = np.array([1, 4, 6, 4, 1], np.float32) / 16


def blur(a):
    for axis in (0, 1):
        p = np.pad(a, [(2, 2) if i == axis else (0, 0) for i in (0, 1)], mode='edge')
        n = a.shape[axis]
        a = sum(k * np.take(p, range(i, i + n), axis) for i, k in enumerate(KERNEL))
    return a


def down(a):
    return blur(a)[::2, ::2]


def up(a, shape):
    return blur(np.repeat(np.repeat(a, 2, 0), 2, 1)[:shape[0], :shape[1]])


def fuse(shots, levels=6, sigma=0.2):
    middle = len(shots) // 2
    moves = [(0, 0) if i == middle else align(y, shots[middle][0]) for i, (y, _) in enumerate(shots)]
    moved = [(shift(y, dy, dx), shift(vu, round(dy / 2), round(dx / 2))) for (y, vu), (dy, dx) in zip(shots, moves)]
    weights = np.stack([np.exp(-((y / 255 - 0.5) ** 2) / (2 * sigma ** 2)) + 1e-4 for y, _ in moved])
    weights /= weights.sum(0)
    out = None
    colour_weights = []
    for (y, _), w in zip(moved, weights):
        gy, gw = [y], [w]
        for _ in range(levels - 1):
            gy.append(down(gy[-1])); gw.append(down(gw[-1]))
        lap = [(a - up(b, a.shape)) * v for a, b, v in zip(gy, gy[1:], gw)] + [gy[-1] * gw[-1]]
        out = lap if out is None else [o + p for o, p in zip(out, lap)]
        colour_weights.append(gw[1])
    y = out[-1]
    for level in out[-2::-1]:
        y = up(y, level.shape) + level
    total = sum(colour_weights)
    vu = sum(vu * (w / total)[..., None] for (_, vu), w in zip(moved, colour_weights))
    return np.clip(y, 0, 255), vu, moves


def sheet(auto, fused, shots):
    page = Image.new('RGB', (2 * W, H + H * 2 // 3))
    page.paste(Image.fromarray(rgb(*auto)), (0, 0)); page.paste(Image.fromarray(rgb(*fused)), (W, 0))
    for i, s in enumerate(shots):
        page.paste(Image.fromarray(rgb(*s)).resize((2 * W // 3, H * 2 // 3)), (i * (2 * W // 3), H))
    return page


def stats(y):
    return f'mean {y.mean():5.1f}, nearly black {100 * (y < 8).mean():4.1f}%, nearly white {100 * (y > 247).mean():4.1f}%'


def one(name, auto, shots, out):
    y, vu, moves = fuse(shots)
    print(f'{name}: moved {moves}')
    for label, picture in [('automatic', auto), *((f'shot {i + 1}', s) for i, s in enumerate(shots)), ('fused', (y, vu))]:
        print(f'  {label:10} {stats(picture[0])}')
        Image.fromarray(rgb(*picture)).save(out / f'{name}-{label.replace(" ", "")}.png')
    sheet(auto, (y, vu), shots).save(out / f'{name}.png')
    return y, moves


def test(out):
    rng = np.random.default_rng(1)
    yy, xx = np.mgrid[0:H + 40, 0:W + 40]
    texture = 1 + 0.5 * np.sign(np.sin(xx / 9) * np.sin(yy / 7)) * (np.sin(xx / 61) > -0.5) + 0.2 * np.sin(xx / 23 + yy / 31)
    window = (xx > 380) & (xx < 600) & (yy > 80) & (yy < 330)
    light = np.where(window, 13.0, 0.6) * texture    # a room, and a window 22 times brighter: within what the shortest shot takes
    def shot(exposure, dy, dx):
        part = light[20 - dy:20 - dy + H, 20 - dx:20 - dx + W] * exposure
        y = 255 * np.clip(part, 0, 1) ** (1 / 2.2) + rng.normal(0, 2, (H, W))
        return np.clip(y, 0, 255).astype(np.float32), np.full((H // 2, W // 2, 2), 128, np.float32)
    given = [(6, -4), (0, 0), (-5, 7)]
    shots = [shot(e, *m) for e, m in zip((0.6, 0.15, 0.0375), given)]
    y, moves = one('test', shot(0.3, 0, 0), shots, out)
    clipped = lambda a: ((a < 8) | (a > 247)).mean()
    ok = all(abs(m[0] + g[0]) <= 1 and abs(m[1] + g[1]) <= 1 for m, g in zip(moves, given)) and clipped(y) < 0.02
    print('as expected' if ok else 'PROBLEM: moves or clipping')
    return ok


if __name__ == '__main__':
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    out = Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
    if sys.argv[1] == '--test':
        sys.exit(not test(out))
    for first in sorted(Path(sys.argv[1]).glob('B[0-9][0-9][0-9]_0.YUV')):
        name = first.name[:4]
        one(name, load(first), [load(first.with_name(f'{name}_{i}.YUV')) for i in (1, 2, 3)], out)
