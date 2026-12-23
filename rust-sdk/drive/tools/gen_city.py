#!/usr/bin/env python3
"""Builds the town of the driving game: core/src/city.rs (tables) and, with --map FILE.png, a plan to look at.

    python3 tools/gen_city.py [--map plan.png]

32 x 32 tiles of 32 m, x to the east, z to the north. Everything is made up here, from the paintbrush calls below and a fixed random
seed. Per tile: a ground colour, flat polygons lying on the ground (roads, pavements, marks) cut to the tile, and objects. For cars: lanes as
polylines from one tile edge to the next, with their successors.
"""
import math, random, sys
from pathlib import Path

N, S = 32, 32.0
HERE = Path(__file__).resolve().parent
rnd = random.Random(211646)

# ------------------------------------------------------------------ the plan: one letter per tile, row 0 = north
# roads: s street, c country road; blocks: H houses F flats O offices K shops P park Q square C church W river T wood G grass Y field M mill
g = [['G'] * N for _ in range(N)]


def rect(x0, r0, x1, r1, ch, only=None):
    for r in range(r0, r1 + 1):
        for x in range(x0, x1 + 1):
            if only is None or g[r][x] in only:
                g[r][x] = ch


rect(0, 0, 31, 31, 'G')
for r in range(N):
    for x in range(N):
        edge = min(x, N - 1 - x, r, N - 1 - r)
        if edge == 0 or (r < 7 and rnd.random() < .45) or (edge == 1 and rnd.random() < .6):
            g[r][x] = 'T'
rect(3, 21, 5, 27, 'Y', 'G'); rect(27, 18, 28, 27, 'Y', 'G'); rect(11, 26, 18, 28, 'Y', 'G'); rect(3, 8, 5, 12, 'Y', 'G')
# town blocks
rect(6, 9, 17, 25, 'H'); rect(21, 9, 26, 25, 'H')
rect(11, 11, 13, 12, 'O'); rect(15, 11, 16, 12, 'O')
rect(11, 14, 13, 16, 'P'); rect(15, 14, 16, 16, 'Q'); g[14][16] = 'C'
rect(11, 18, 13, 19, 'K'); rect(15, 18, 16, 19, 'K'); rect(7, 14, 9, 16, 'F'); rect(7, 18, 9, 19, 'F')
rect(15, 21, 16, 23, 'F'); rect(22, 14, 24, 16, 'K'); rect(22, 18, 24, 19, 'F'); rect(11, 21, 13, 23, 'P', 'H'); rect(11, 21, 12, 22, 'H')
rect(18, 9, 18, 25, 'P'); rect(20, 9, 20, 25, 'P')
# the river
rect(22, 0, 22, 4, 'W'); rect(19, 4, 22, 4, 'W'); rect(19, 4, 19, 31, 'W')


def road(x0, r0, x1, r1, ch):
    for r in range(min(r0, r1), max(r0, r1) + 1):
        for x in range(min(x0, x1), max(x0, x1) + 1):
            g[r][x] = {'W': 'B', 'B': 'B'}.get(g[r][x], ch if g[r][x] not in 'sc' else g[r][x])


for x in (6, 10, 14, 17):
    road(x, 10, x, 24, 's')
for x in (21, 25):
    road(x, 10, x, 24, 's')
for r in (10, 13, 17, 20, 24):
    road(6, r, 17, r, 's'); road(21, r, 25, r, 's')
road(17, 13, 21, 13, 's'); road(17, 20, 21, 20, 's')
g[21][10] = g[22][10] = g[23][10] = 'H'          # a missing piece here and there, so that the blocks differ
g[18][6] = g[19][6] = 'H'
# the ring road, and what joins it to the town
road(2, 7, 29, 7, 'c'); road(2, 7, 2, 29, 'c'); road(2, 29, 29, 29, 'c'); road(29, 7, 29, 29, 'c')
road(2, 17, 6, 17, 'c'); road(25, 13, 29, 13, 'c'); road(14, 7, 14, 10, 'c'); road(17, 24, 17, 29, 'c'); road(23, 24, 23, 29, 'c')
# the hill road
road(7, 7, 7, 4, 'c'); road(7, 4, 4, 4, 'c'); road(4, 4, 4, 2, 'c'); road(4, 2, 11, 2, 'c'); road(11, 2, 11, 5, 'c')
road(11, 5, 17, 5, 'c'); road(17, 5, 17, 7, 'c')
g[3][12] = 'M'; g[26][27] = 'M'

ROADS = 'scB'
DIRS = [(0, 1), (1, 0), (0, -1), (-1, 0)]        # N E S W as (dx, dz)


def at(x, z):                                       # z counts to the north: row 31 - z
    return g[N - 1 - z][x] if 0 <= x < N and 0 <= z < N else 'T'


def mask(x, z):
    return sum(1 << d for d, (dx, dz) in enumerate(DIRS) if at(x + dx, z + dz) in ROADS) if at(x, z) in ROADS else 0


# ------------------------------------------------------------------ heights at tile corners, in metres
def height(cx, cz):
    x, z = cx * S, cz * S
    h = 0.0
    for px, pz, r, top in ((250, 900, 170, 34), (430, 960, 120, 20), (60, 780, 130, 16), (640, 940, 150, 14), (900, 900, 170, 22),
                           (960, 420, 120, 9), (30, 380, 90, 8), (560, 30, 90, 6)):
        h += top * math.exp(-((x - px) ** 2 + (z - pz) ** 2) / (r * r))
    d = max(5.2 - cx, cx - 27.2, 5.2 - cz, cz - 22.6, 0)                       # flat in and around the town
    river = 1.0
    for rx, rz0, rz1 in ((19, 0, 27), (22, 27, 31)):
        if rz0 - 1 <= cz <= rz1 + 1:
            river = min(river, max(0, min(1, (max(rx - cx, cx - rx - 1, 0)) / 2.5)))
    if 26 <= cz <= 29 and 18 <= cx <= 24:
        river = 0
    return h * min(1, d / 2.6) * river


HF = [[height(x, z) for x in range(N + 1)] for z in range(N + 1)]
for _ in range(80):                                 # no slope over 12 %
    for z in range(N + 1):
        for x in range(N + 1):
            HF[z][x] = min([HF[z][x]] + [HF[b][a] + 3.8 for a, b in ((x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)) if 0 <= a <= N and 0 <= b <= N])
H = [[round(HF[z][x] * 8) for x in range(N + 1)] for z in range(N + 1)]     # 1/8 m

# ------------------------------------------------------------------ flat polygons
polys = {(x, z): [] for x in range(N) for z in range(N)}
ASPHALT, PAVE, LINE, GRASS, PLAZA, EARTH, WATER = range(7)


def clip(p, x0, z0, x1, z1):
    for axis, lim, sign in ((0, x0, 1), (0, x1, -1), (1, z0, 1), (1, z1, -1)):
        out = []
        for i, a in enumerate(p):
            b = p[(i + 1) % len(p)]
            da, db = sign * (a[axis] - lim), sign * (b[axis] - lim)
            if da >= 0:
                out.append(a)
            if (da > 0 > db) or (da < 0 < db):
                t = da / (da - db)
                out.append((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
        p = out
        if len(p) < 3:
            return []
    return p


def poly(p, kind, near=0):
    """near: 1 = only drawn close by."""
    area = sum(p[i][0] * p[(i + 1) % len(p)][1] - p[(i + 1) % len(p)][0] * p[i][1] for i in range(len(p)))
    if area < 0:
        p = p[::-1]
    for tx in range(max(0, int(min(q[0] for q in p) // S)), min(N, int(max(q[0] for q in p) // S) + 1)):
        for tz in range(max(0, int(min(q[1] for q in p) // S)), min(N, int(max(q[1] for q in p) // S) + 1)):
            c = clip(p, tx * S, tz * S, tx * S + S, tz * S + S)
            ca = abs(sum(c[i][0] * c[(i + 1) % len(c)][1] - c[(i + 1) % len(c)][0] * c[i][1] for i in range(len(c)))) / 2 if c else 0
            if ca > .05:
                q = []
                for a, b in c:
                    v = (max(0, min(256, round((a - tx * S) * 8))), max(0, min(256, round((b - tz * S) * 8))))
                    if not q or q[-1] != v:
                        q.append(v)
                if q[0] == q[-1]:
                    q.pop()
                if len(q) >= 3:
                    polys[tx, tz].append((kind, near, q))


def box(x0, z0, x1, z1, kind, near=0):
    poly([(x0, z0), (x1, z0), (x1, z1), (x0, z1)], kind, near)


HALF, WALK = 4.0, 2.5
LANE = 2.0
lanes = {}                                          # start key -> list of (polyline, end key, info)


def key(p, d):
    return round(p[0] * 4), round(p[1] * 4), d


def lane(pts, d0, d1, **info):
    lanes.setdefault(key(pts[0], d0), []).append(dict(pts=pts, d0=d0, end=key(pts[-1], d1), d1=d1, **info))


def arc(cx, cz, r, a0, a1, n):
    return [(cx + r * math.cos(a0 + (a1 - a0) * i / n), cz + r * math.sin(a0 + (a1 - a0) * i / n)) for i in range(n + 1)]


def arc_road(cx, cz, r, a0, a1, town, tiles):
    n = 10 if r > 20 else 6
    if town:
        ri, ro = r - HALF - WALK, r + HALF + WALK
        for i in range(n):
            t0, t1 = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
            poly([(cx + q * math.cos(t), cz + q * math.sin(t)) for q, t in ((ri, t0), (ro, t0), (ro, t1), (ri, t1))], PAVE)
    for i in range(n):
        t0, t1 = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
        poly([(cx + q * math.cos(t), cz + q * math.sin(t)) for q, t in ((r - HALF, t0), (r + HALF, t0), (r + HALF, t1), (r - HALF, t1))], ASPHALT)
        if not town:
            for e in (r - HALF + .3, r + HALF - .3):
                poly([(cx + q * math.cos(t), cz + q * math.sin(t)) for q, t in ((e - .12, t0), (e + .12, t0), (e + .12, t1), (e - .12, t1))], LINE, 1)
    m = max(2, round(abs(a1 - a0) * r / 6))
    for i in range(m):
        t0 = a0 + (a1 - a0) * (i + .25) / m
        t1 = a0 + (a1 - a0) * (i + .75) / m
        poly([(cx + q * math.cos(t), cz + q * math.sin(t)) for q, t in ((r - .13, t0), (r + .13, t0), (r + .13, t1), (r - .13, t1))], LINE, 1)


def heading_dir(dx, dz):
    return (0 if dz > 0 else 2) if abs(dz) > abs(dx) else (1 if dx > 0 else 3)


big = {}                                            # tiles taken by wide bends of the country roads
for z in range(N):
    for x in range(N):
        m = mask(x, z)
        if at(x, z) != 'c' or m not in (3, 6, 12, 9):
            continue
        ds = [d for d in range(4) if m >> d & 1]
        nb = [(x + DIRS[d][0], z + DIRS[d][1]) for d in ds]
        if all(at(*t) == 'c' and mask(*t) in (5, 10) and t not in big for t in nb) and (x, z) not in big:
            for t in [(x, z)] + nb:
                big[t] = (x, z)
            c = [(x + .5) * S, (z + .5) * S]
            for d in ds:
                c[0] += DIRS[d][0] * 48; c[1] += DIRS[d][1] * 48
            # from the far edge of the first neighbour to that of the second
            ends = [((x + .5 + 1.5 * DIRS[d][0]) * S, (z + .5 + 1.5 * DIRS[d][1]) * S) for d in ds]
            a = [math.atan2(e[1] - c[1], e[0] - c[0]) for e in ends]
            while a[1] - a[0] > math.pi: a[1] -= 2 * math.pi
            while a[0] - a[1] > math.pi: a[1] += 2 * math.pi
            arc_road(c[0], c[1], 48, a[0], a[1], False, None)
            for i, j in ((0, 1), (1, 0)):
                ccw = a[j] > a[i]
                pts = arc(c[0], c[1], 48 + (LANE if ccw else -LANE), a[i], a[j], 12)
                lane(pts, (ds[i] + 2) % 4, ds[j], tiles=[nb[i], (x, z), nb[j]], limit=70, turn=0, junction=None)

lights = {}
for z in range(N):
    for x in range(N):
        t = at(x, z)
        if t not in ROADS or (x, z) in big:
            continue
        m = mask(x, z)
        town = t == 's' or (t == 'B' and z in (N - 1 - 13, N - 1 - 20))
        cx, cz = (x + .5) * S, (z + .5) * S
        arms = [d for d in range(4) if m >> d & 1]
        junction = len(arms) > 2
        if len(arms) == 2 and (arms[1] - arms[0]) % 2 == 1:
            sx = sum(DIRS[d][0] for d in arms); sz = sum(DIRS[d][1] for d in arms)
            ox, oz = cx + sx * 16, cz + sz * 16
            a = [math.atan2(cz + DIRS[d][1] * 16 - oz, cx + DIRS[d][0] * 16 - ox) for d in arms]
            while a[1] - a[0] > math.pi: a[1] -= 2 * math.pi
            while a[0] - a[1] > math.pi: a[1] += 2 * math.pi
            arc_road(ox, oz, 16, a[0], a[1], town, None)
        else:
            w = HALF + WALK
            if town:
                for d in arms:
                    dx, dz = DIRS[d]
                    if dx == 0:
                        box(cx - w, min(cz, cz + dz * 16), cx + w, max(cz, cz + dz * 16), PAVE)
                    else:
                        box(min(cx, cx + dx * 16), cz - w, max(cx, cx + dx * 16), cz + w, PAVE)
                if junction:
                    box(cx - w, cz - w, cx + w, cz + w, PAVE)
            straight = arms in ([0, 2], [1, 3])
            for d in arms:
                dx, dz = DIRS[d]
                if straight and d >= 2:
                    continue
                a0 = -16 if straight else 0
                if dx == 0:
                    box(cx - HALF, cz + min(a0 * dz, 16 * dz), cx + HALF, cz + max(a0 * dz, 16 * dz), ASPHALT)
                else:
                    box(cx + min(a0 * dx, 16 * dx), cz - HALF, cx + max(a0 * dx, 16 * dx), cz + HALF, ASPHALT)
            if junction:
                box(cx - HALF, cz - HALF, cx + HALF, cz + HALF, ASPHALT)
            for d in arms:                             # marks: dashes, and at junctions a stop line and a crossing
                dx, dz = DIRS[d]
                px, pz = dz, -dx                       # to the right when driving outwards
                def bar(a, b, l, r, near=1):
                    p = [(cx + dx * u + px * v, cz + dz * u + pz * v) for u, v in ((a, l), (b, l), (b, r), (a, r))]
                    poly(p, LINE, near)
                if junction:
                    bar(12, 15, -.13, .13)
                    if town:
                        bar(10.2, 10.7, -HALF + .3, -.3)
                        for k in range(5):
                            bar(6.2, 8.8, -3.4 + k * 1.55, -2.7 + k * 1.55)
                    else:
                        bar(6.2, 6.7, -HALF + .3, -.3)
                else:
                    for u in (1.5, 7.5, 13):
                        bar(u, u + 3, -.13, .13)
                    if not town:
                        for v in (-HALF + .3, HALF - .3):
                            bar(0, 16, v - .12, v + .12)
        light = junction and town and (len(arms) == 4 or rnd.random() < .5)
        if light:
            lights[x, z] = arms
        for d in arms:                                 # lanes: coming in through side d
            ix, iz = -DIRS[d][0], -DIRS[d][1]          # direction of travel when entering
            rx, rz = iz, -ix
            p0 = (cx - ix * 16 + rx * LANE, cz - iz * 16 + rz * LANE)
            din = heading_dir(ix, iz)
            for e in arms:
                if e == d:
                    continue
                ox, oz = DIRS[e]
                qx, qz = oz, -ox
                p1 = (cx + ox * 16 + qx * LANE, cz + oz * 16 + qz * LANE)
                rel = (e - din) % 4                    # 0 straight on, 1 right, 3 left
                if rel == 0:
                    pts = [p0, p1]
                else:
                    # quarter circle about the corner shared by the two sides; straight run-ins at junctions make it tighter
                    lead = 0.0
                    c0 = (cx - ix * 16 + ox * 16, cz - iz * 16 + oz * 16)
                    r = 16 - LANE if rel == 1 else 16 + LANE
                    if junction:
                        lead = 7.0 if rel == 1 else 5.0
                    rr = r - lead
                    cc = (c0[0] + (ix - ox) * 0 + ix * lead - ox * lead, c0[1] + iz * lead - oz * lead) if junction else c0
                    a0 = math.atan2(p0[1] + iz * lead - cc[1], p0[0] + ix * lead - cc[0])
                    a1 = math.atan2(p1[1] - oz * lead - cc[1], p1[0] - ox * lead - cc[0])
                    while a1 - a0 > math.pi: a1 -= 2 * math.pi
                    while a0 - a1 > math.pi: a1 += 2 * math.pi
                    mid = arc(cc[0], cc[1], rr, a0, a1, 5 if rel == 1 else 7)
                    pts = ([p0] if junction else []) + mid + ([p1] if junction else [])
                lane(pts, din, e, tiles=[(x, z)], limit=(50 if town else 70) if not junction else 50, turn=rel, junction=(x, z) if junction else None)

# ------------------------------------------------------------------ objects: type, x, z, w, d (1/8 m in the tile), h (1/4 m), a, b
BOX, GABLE, TREE, FIR, LAMP, LIGHT, PARKED, WALL, CHURCH, FOUNTAIN, MILL, STALL, BOAT, HEDGE, SHOP, PERSON, BENCH, RAIL = range(18)
objs = {(x, z): [] for x in range(N) for z in range(N)}


def obj(tx, tz, kind, x, z, w=0, d=0, h=0, a=0, b=0):
    v = [kind] + [max(0, min(255, round(q * 8))) for q in (x, z, w, d)] + [round(h * 4), a, b]
    objs[tx, tz].append(v)


def building(tx, tz, zone, x0, z0, x1, z1, face):
    """One building in the rectangle (metres in the tile), its front towards direction `face`."""
    w, d = x1 - x0, z1 - z0
    cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    if zone == 'H':
        ww, dd = min(w - 3, rnd.uniform(8, 10.5)), min(d - 1, rnd.uniform(6.5, 8.5))
        if face in (1, 3):
            ww, dd = min(w - 1, rnd.uniform(6.5, 8.5)), min(d - 3, rnd.uniform(8, 10.5))
        obj(tx, tz, GABLE, cx, cz, ww, dd, rnd.choice((3, 5.5, 5.5)), rnd.randrange(5), (1 if ww > dd else 0) | rnd.randrange(2) << 1)
    elif zone == 'K':
        obj(tx, tz, SHOP, cx, cz, w - .2, d - .2, rnd.choice((6.5, 9.5, 9.5, 12.5)), rnd.randrange(5), face | rnd.randrange(4) << 2)
    elif zone == 'F':
        obj(tx, tz, BOX, cx, cz, w - .4, d - .4, rnd.choice((12, 15, 15, 18)), rnd.randrange(5), 0)
    elif zone == 'O':
        obj(tx, tz, BOX, cx, cz, w - .4, d - .4, rnd.choice((18, 24, 30, 36)), 2 + rnd.randrange(3), 1)


BUILT = 'HKFO'
for z in range(N):
    for x in range(N):
        t = at(x, z)
        m = mask(x, z)
        if t == 's':
            arms = [d for d in range(4) if m >> d & 1]
            if arms in ([0, 2], [1, 3]):
                ns = arms == [0, 2]
                for side in (1, 3) if ns else (0, 2):
                    dx, dz = DIRS[side]
                    zone = at(x + dx, z + dz)
                    lo, hi = (23.5, 32) if dx + dz > 0 else (0, 8.5)
                    if zone in BUILT:
                        for u0, u1 in ((0, 16), (16, 32)):
                            if zone == 'H' and rnd.random() < .12:
                                q = (u0 + u1) / 2, (lo + hi) / 2
                                obj(x, z, TREE, *(q[::-1] if ns else q), h=rnd.uniform(5, 8), a=rnd.randrange(4))
                                continue
                            if ns:
                                building(x, z, zone, lo, u0, hi, u1, (side + 2) % 4)
                            else:
                                building(x, z, zone, u0, lo, u1, hi, (side + 2) % 4)
                    else:
                        for u in (6, 22):
                            v = (lo + hi) / 2 + rnd.uniform(-1.5, 1.5)
                            obj(x, z, TREE, *((v, u) if ns else (u, v)), h=rnd.uniform(5, 8), a=rnd.randrange(4))
                    edge = 22.2 if dx + dz > 0 else 9.8
                    u = 16 if dx + dz > 0 else 1.5
                    obj(x, z, LAMP, *((edge, u) if ns else (u, edge)), h=6, a=(side + 2) % 4)
                    if zone in 'HFK' and rnd.random() < .75:                 # cars at the kerb, half on the pavement
                        for u in rnd.sample((5, 11, 21, 27), rnd.choice((1, 1, 2))):
                            v = 21.1 if dx + dz > 0 else 10.9
                            obj(x, z, PARKED, *((v, u) if ns else (u, v)), a=rnd.randrange(6), b=(0 if ns else 1) + 2 * rnd.randrange(2))
                    if zone in 'KOQFP' or rnd.random() < .4:
                        obj(x, z, PERSON, *((edge + (.4 if dx + dz > 0 else -.4), 16) if ns else (16, edge + (.4 if dx + dz > 0 else -.4))), a=rnd.randrange(256), b=side)
            else:
                for qx, qz in ((0, 0), (1, 0), (0, 1), (1, 1)):
                    sx, sz = 2 * qx - 1, 2 * qz - 1
                    near = [at(x + sx, z + sz)]
                    if at(x + sx, z) not in ROADS: near = [at(x + sx, z)]
                    elif at(x, z + sz) not in ROADS: near = [at(x, z + sz)]
                    zone = near[0]
                    a0, b0 = (23.7 if qx else 0), (23.7 if qz else 0)
                    if zone in 'KFO':
                        building(x, z, zone, a0, b0, a0 + 8.3, b0 + 8.3, 1 if not qx else 3)
                    elif zone in 'HPQ':
                        obj(x, z, TREE, a0 + 4, b0 + 4, h=rnd.uniform(5, 8), a=rnd.randrange(4))
                if (x, z) in lights:
                    for d in arms:                      # the pole stands right of the stop line of those coming in through side d
                        ix, iz = -DIRS[d][0], -DIRS[d][1]
                        rx, rz = iz, -ix
                        obj(x, z, LIGHT, 16 - ix * 9.6 + rx * 5, 16 - iz * 9.6 + rz * 5, h=3.4, a=d)
                elif len(arms) == 2:                    # a bend: on the inner pavement
                    sx = sum(DIRS[d][0] for d in arms); sz = sum(DIRS[d][1] for d in arms)
                    obj(x, z, LAMP, 16 + sx * 9.4, 16 + sz * 9.4, h=6, a=3 if sx > 0 else 1)
                else:
                    obj(x, z, LAMP, 22.6, 22.6, h=6, a=2)
        elif t == 'c':
            if (x, z) in big or m in (5, 10):
                for _ in range(2 if (x, z) not in big else 1):
                    ns = m & 5
                    v, u = rnd.choice((3, 5, 28, 30)) , rnd.uniform(3, 29)
                    if (x, z) in big:
                        continue
                    obj(x, z, rnd.choice((TREE, FIR)), *((v, u) if ns else (u, v)), h=rnd.uniform(5, 9), a=rnd.randrange(4))
        elif t == 'B':
            ew = m & 10
            for v in (11.0, 21.0):
                obj(x, z, RAIL, *((16, v) if ew else (v, 16)), *((31.8, .5) if ew else (.5, 31.8)), 1.0, 0)
        elif t in BUILT:
            if t == 'H':
                for _ in range(rnd.choice((2, 3))):
                    obj(x, z, TREE, rnd.uniform(4, 28), rnd.uniform(4, 28), h=rnd.uniform(4, 7), a=rnd.randrange(4))
                if rnd.random() < .5:
                    obj(x, z, HEDGE, 16, 16, 24, 1, 1.4)
            else:
                building(x, z, t, 5, 5, 19, 17, 0)
                obj(x, z, TREE, 25, 25, h=6, a=1)
                if t != 'O':
                    obj(x, z, TREE, 8, 25, h=5, a=2)
        elif t == 'P':
            riverside = x in (18, 20)
            for _ in range(2 if riverside else 4):
                obj(x, z, rnd.choice((TREE, TREE, FIR)), rnd.uniform(3, 29), rnd.uniform(3, 29), h=rnd.uniform(5, 9), a=rnd.randrange(4))
            if riverside:
                obj(x, z, BENCH, 12 if x == 18 else 20, 16, 1, 3, .5, 0)
            elif (x, z) == (12, N - 1 - 15):
                poly([((x + .5) * S + 11 * math.cos(k * math.pi / 4), (z + .5) * S + 8 * math.sin(k * math.pi / 4)) for k in range(8)], WATER)
                objs[x, z] = [o for o in objs[x, z] if abs(o[1] / 8 - 16) > 11 or abs(o[2] / 8 - 16) > 8]
            obj(x, z, PERSON, 8, 16, a=rnd.randrange(256), b=1)
        elif t == 'Q':
            if (x, z) == (15, N - 1 - 15):
                obj(x, z, FOUNTAIN, 16, 16, 8, 8, 1.2)
            for _ in range(3):
                q = rnd.uniform(4, 28), rnd.uniform(4, 28)
                if (x, z) != (15, N - 1 - 15) or max(abs(q[0] - 16), abs(q[1] - 16)) > 8:
                    obj(x, z, STALL, *q, 3.2, 2.4, 2.4, rnd.randrange(5))
            obj(x, z, PERSON, 16, 5, a=rnd.randrange(256), b=0); obj(x, z, PERSON, 27, 16, a=rnd.randrange(256), b=1)
        elif t == 'C':
            obj(x, z, CHURCH, 16, 15, 10, 18, 9, 0)
            obj(x, z, TREE, 4, 27, h=8, a=1); obj(x, z, TREE, 28, 27, h=8, a=2)
        elif t == 'T':
            for i in range(5):
                obj(x, z, FIR if (rnd.random() < .7) else TREE, 5 + (i % 3) * 10 + rnd.uniform(-2, 2), 7 + (i // 3) * 15 + rnd.uniform(-3, 3), h=rnd.uniform(7, 12), a=rnd.randrange(4))
        elif t == 'G':
            if rnd.random() < .55:
                obj(x, z, TREE, rnd.uniform(4, 28), rnd.uniform(4, 28), h=rnd.uniform(5, 9), a=rnd.randrange(4))
        elif t == 'Y':
            for i in range(4):
                box(x * S + 2 + i * 8, z * S, x * S + 5 + i * 8, z * S + S, EARTH, 0)
        elif t == 'M':
            obj(x, z, MILL, 16, 16, 6, 6, 9)
        elif t == 'W':
            if rnd.random() < .25:
                obj(x, z, BOAT, 16, 16, 2.6, 8, 1.6, rnd.randrange(5))
        if t in 'WB':                                    # walls along the banks (the bridge's road gets rails instead)
            for d, (dx, dz) in enumerate(DIRS):
                if at(x + dx, z + dz) in 'WB' and not (t == 'B' and m >> d & 1):
                    continue
                if t == 'B' and m >> d & 1:
                    for u in (4.7, 27.3):
                        obj(x, z, WALL, *((16 + dx * 15.7, u) if dx else (u, 16 + dz * 15.7)), *((.5, 9.4) if dx else (9.4, .5)), 1, 0)
                else:
                    obj(x, z, WALL, 16 + dx * 15.7, 16 + dz * 15.7, .5 if dx else 32, 32 if dx else .5, 1, 0)

# ------------------------------------------------------------------ street names, by the line a street lies on
NAMES = ["", "RUE DES TILLEULS", "RUE DU MOULIN", "RUE DE LA GARE", "RUE DU QUAI", "QUAI DE L'EST", "RUE DU VERGER", "PROMENADE NORD", "RUE DU PONT",
         "RUE DU MARCHÉ", "RUE DU FOUR", "ALLÉE DU SUD", "ROCADE", "RUE DE LA BUTTE", "RUE DU BOURG"]
COLS = {6: 1, 10: 2, 14: 3, 17: 4, 21: 5, 25: 6}
ROWS = {10: 7, 13: 8, 17: 9, 20: 10, 24: 11}


def name(x, z):
    r = N - 1 - z
    t = at(x, z)
    m = mask(x, z)
    if t in 'sB' and m in (5, 10):
        n = COLS.get(x, 0) if m == 5 else ROWS.get(r, 0)
        if n:
            return n
    if t in 'cB':
        return 13 if r < 7 else 12 if x in (2, 29) or r in (7, 29) else 14
    return 0


# ------------------------------------------------------------------ out
GROUND = {'s': 0, 'c': 1, 'B': 3, 'H': 1, 'F': 1, 'O': 2, 'K': 2, 'P': 1, 'Q': 4, 'C': 1, 'W': 3, 'T': 5, 'G': 1, 'Y': 6, 'M': 1}


def ground(x, z):
    t = at(x, z)
    if t == 's':                                        # grass between the houses, paving in the centre
        around = ''.join(at(x + a, z + b) for a in (-1, 0, 1) for b in (-1, 0, 1))
        return 2 if sum(around.count(c) for c in 'KOQF') > sum(around.count(c) for c in 'HP') else 1
    return GROUND[t]


edges, node_list, start_of = [], [], {}
flat = [(k, e) for k in sorted(lanes) for e in lanes[k]]
for i, (k, e) in enumerate(flat):
    start_of.setdefault(k, []).append(i)
jid = {}
tile_edges = {(x, z): [] for x in range(N) for z in range(N)}
for i, (k, e) in enumerate(flat):
    succ = start_of.get(e['end'], [])
    assert succ, (k, e)
    assert len(succ) <= 3
    j = 0
    if e['junction']:
        j = jid.setdefault(e['junction'], len(jid) + 1)
    length = sum(math.dist(a, b) for a, b in zip(e['pts'], e['pts'][1:]))
    edges.append((len(node_list), len(e['pts']), (succ + [0xffff] * 3)[:3], j, 1 if e['junction'] in lights else 0, e['turn'], e['d0'], e['d1'], e['limit'], round(length * 16)))
    run = 0.0                                           # and how far along the lane each node is
    for n, (a, b) in enumerate(e['pts']):
        run += math.dist(e['pts'][n - 1], (a, b)) if n else 0
        node_list.append((round(a * 16), round(b * 16), round(run * 16)))
    for t in e['tiles']:
        tile_edges[t].append(i)
order = [(x, z) for z in range(N) for x in range(N)]
out = ['//! The town: written by tools/gen_city.py, do not edit.', '#![cfg_attr(rustfmt, rustfmt_skip)]', '',
       'use crate::map::{Edge, Obj, Poly};', '']


def table(name_, ty, rows, per=16):
    out.append(f'pub static {name_}: [{ty}; {len(rows)}] = [')
    for i in range(0, len(rows), per):
        out.append('    ' + ', '.join(map(str, rows[i:i + per])) + ',')
    out.append('];')


table('HEIGHTS', 'i16', [H[z][x] for z in range(N + 1) for x in range(N + 1)], 33)
table('GROUND', 'u8', [ground(x, z) for x, z in order], 32)
table('STREET', 'u8', [name(x, z) for x, z in order], 32)
table('MASK', 'u8', [mask(x, z) | (16 if (x, z) in lights else 0) for x, z in order], 32)
verts, prow, pidx, orow, oidx = [], [], [0], [], [0]
for t in order:
    for kind, near, q in sorted(polys[t], key=lambda p: {PAVE: 0, EARTH: 0, WATER: 0, ASPHALT: 1, LINE: 2}[p[0]]):
        prow.append(f'Poly {{ first: {len(verts)}, n: {len(q)}, kind: {kind | near << 4} }}')
        verts += q
    pidx.append(len(prow))
    for o in objs[t]:
        orow.append('Obj([' + ', '.join(map(str, o)) + '])')
    oidx.append(len(orow))
# the highest thing on each tile above its ground, 1/4 m: what stands behind taller houses is not drawn
TOPS = {TREE: 1, FIR: 1, MILL: 1.5, CHURCH: 3.2, LAMP: 1.1}
table('TOP', 'u8', [min(255, math.ceil(max([3] + [o[5] * TOPS.get(o[0], 1) + (max(o[3], o[4]) / 5 if o[0] == GABLE else 3) for o in objs[t]]))) for t in order], 32)
table('POLY_INDEX', 'u16', pidx, 32); table('POLYS', 'Poly', prow, 4)
table('VERTS', '[u16; 2]', [f'[{a}, {b}]' for a, b in verts], 12)
table('OBJ_INDEX', 'u16', oidx, 32); table('OBJS', 'Obj', orow, 5)
table('NODES', '[u16; 3]', [f'[{a}, {b}, {c}]' for a, b, c in node_list], 8)
table('EDGES', 'Edge', [f'Edge {{ first: {a}, n: {n}, next: [{s[0]}, {s[1]}, {s[2]}], junction: {j}, lights: {l}, turn: {t}, from: {d0}, to: {d1}, limit: {v}, length: {le} }}'
                        for a, n, s, j, l, t, d0, d1, v, le in edges], 2)
ti, tl = [0], []
for t in order:
    tl += tile_edges[t]; ti.append(len(tl))
table('TILE_EDGE_INDEX', 'u16', ti, 32); table('TILE_EDGES', 'u16', tl, 24)
out.append(f'pub static NAMES: [&str; {len(NAMES)}] = [' + ', '.join(f'"{n}"' for n in NAMES) + '];')
(HERE.parent / 'core/src/city.rs').write_text('\n'.join(out) + '\n')
print('\n'.join(''.join(r) for r in g))
print(f'{len(prow)} polygons ({len(verts)} corners), {len(orow)} objects, {len(edges)} lanes ({len(node_list)} nodes), {len(jid)} junctions, {len(lights)} with lights, '
      f'heights {min(map(min, H)) / 8}..{max(map(max, H)) / 8} m')
slope = max(abs(H[z][x] - H[z][x + 1]) for z in range(N + 1) for x in range(N)) / 256
print('steepest tile edge', slope)

if '--map' in sys.argv:
    from PIL import Image, ImageDraw
    K = 1.5
    im = Image.new('RGB', (int(N * S * K),) * 2, (90, 150, 70)); dr = ImageDraw.Draw(im)
    P = lambda x, z: (x * K, (N * S - z) * K)
    gc = [(120, 120, 120), (100, 160, 80), (170, 165, 155), (60, 110, 170), (190, 180, 150), (50, 100, 50), (190, 180, 90)]
    pc = [(70, 70, 75), (150, 150, 150), (255, 255, 255), (0, 200, 0), (200, 200, 180), (170, 150, 80), (60, 120, 200)]
    for (x, z) in order:
        dr.polygon([P(x * S, z * S), P(x * S + S, z * S), P(x * S + S, z * S + S), P(x * S, z * S + S)], fill=gc[ground(x, z)])
        for kind, near, q in sorted(polys[x, z], key=lambda p: {PAVE: 0, EARTH: 0, WATER: 0, ASPHALT: 1, LINE: 2}[p[0]]):
            dr.polygon([P(x * S + a / 8, z * S + b / 8) for a, b in q], fill=pc[kind])
    for t in order:
        for o in objs[t]:
            x, z = t[0] * S + o[1] / 8, t[1] * S + o[2] / 8
            w, d = max(1, o[3] / 16), max(1, o[4] / 16)
            col = [(200, 90, 70), (210, 130, 80), (20, 90, 20), (10, 70, 30), (255, 255, 0), (255, 0, 0), (0, 0, 255), (90, 90, 90), (240, 240, 240)][min(o[0], 8)]
            dr.rectangle([P(x - w, z + d), P(x + w, z - d)], fill=col)
    for k, e in flat:
        dr.line([P(*p) for p in e['pts']], fill=(255, 120, 0))
    im.save(sys.argv[sys.argv.index('--map') + 1])

# the sine table, 0..90 degrees in 256 steps, 1.0 = 16384
(HERE.parent / 'core/src/trig.rs').write_text('//! Written by tools/gen_city.py.\npub static SIN: [i16; 257] = [' +
                                              ', '.join(str(round(16384 * math.sin(math.pi / 2 * i / 256))) for i in range(257)) + '];\n')
