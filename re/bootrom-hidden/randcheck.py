# Every word of the KiB again, one step at a time, with random registers and flags, against what the listing says it does. Then: which other
# instructions would have given the same in every run?  (0x10017c was listed wrong because r4 had always been a multiple of 4.)
#   python randcheck.py run OUT.jsonl [RUNS]     on the camera (romprobe running)
#   python randcheck.py look OUT.jsonl           on the computer
import json, random, sys, time
sys.path.insert(0, '../../emu/tools')
import hidden_rom
M32, RAM, ARENA0, ARENA1 = 0xffffffff, 0x02000000, 0x02100000, 0x02300000
WORDS = {a: w for a, w, _, _ in hidden_rom.words()}; TEXT = {a: t for a, _, _, t in hidden_rom.words()}
s32 = lambda v: (v & M32) - (1 << 32 if v & 0x80000000 else 0)
s16 = lambda v: (v & 0xffff) - (0x10000 if v & 0x8000 else 0)
KEYS = (0x9268, 0x9264)                       # registers that can hold anything while the flash is not read
LIVE = {0x100354: (3, 0x8848), 0x10033c: (3, 0x8850)}    # may only be written what they hold
def fields(w): return w >> 26, w >> 21 & 31, w >> 16 & 31, w >> 11 & 31, w & 0xffff
def pattern(a): return 0x08000000 | (a - RAM) >> 2 & 0xffffff
def act(w, pc, r, f, c, sprs):
    """What WORD does: (next address, {register: value}, flag, {address: word written}, {special register: value}); None if not known."""
    op, d, a, b, i = fields(w); n = pc + 4; R = {}; W = {}; S = {}
    def out(v, at=n): R.update({d: v & M32} if d else {}); return at, R, f, W, S
    off = ((w & 0x3ffffff) ^ 0x2000000) - 0x2000000
    if op == 0: return (pc + 4 * off) & M32, R, f, W, S
    if op == 1: return (pc + 4 * off) & M32, {9: n}, f, W, S
    if op in (3, 4): return ((pc + 4 * off) & M32 if f == (op == 4) else n), R, f, W, S
    if op == 5: return (n, R, f, W, S) if w >> 24 == 0x15 else None
    if op == 6: return out(i << 16) if not w >> 16 & 1 else None
    if op == 0x11: return r[b], R, f, W, S
    if op == 0x12: return r[b], {9: n}, f, W, S
    if 0x21 <= op <= 0x26:
        at = (r[a] + s16(i)) & M32; size = {0x21: 4, 0x22: 4, 0x23: 1, 0x24: 1, 0x25: 2, 0x26: 2}[op]
        if at % size: return n, R, f, W, S          # skipped, as measured
        if not ARENA0 <= at < ARENA1: return None
        v = pattern(at) >> 8 * (at & 3) & (1 << 8 * size) - 1
        if op in (0x24, 0x26) and v >> 8 * size - 1: v -= 1 << 8 * size
        return out(v)
    if op == 0x27: return out(r[a] + s16(i))
    if op == 0x28: return out(r[a] + s16(i) + c)
    if op == 0x29: return out(r[a] & i)
    if op == 0x2a: return out(r[a] | i)
    if op == 0x2b: return out(r[a] ^ s16(i))
    if op == 0x2c: return out(r[a] * s16(i))
    if op == 0x2d:
        k = r[a] | i
        return out(sprs[k]) if k in sprs else None
    if op == 0x2e:
        n5, v = w & 31, r[a]; k = w >> 6 & 3
        return out([v << n5, v >> n5, s32(v) >> n5, v >> n5 | v << (32 - n5)][k]) if not w & 0x20 else None
    if op in (0x2f, 0x39):
        x, y = r[a], (s16(i) & M32 if op == 0x2f else r[b]); u, v = s32(x), s32(y)
        k = {0: x == y, 1: x != y, 2: x > y, 3: x >= y, 4: x < y, 5: x <= y, 10: u > v, 11: u >= v, 12: u < v, 13: u <= v}.get(d)
        return None if k is None else (n, R, k, W, S)
    if op == 0x30:
        k = r[a] | (d << 11 | w & 0x7ff)
        return n, R, f, W, {k: r[b]}
    if 0x35 <= op <= 0x37:
        at = (r[a] + s16(d << 11 | w & 0x7ff)) & M32; size = {0x35: 4, 0x36: 1, 0x37: 2}[op]
        if at % size: return n, R, f, W, S
        if not ARENA0 <= at < ARENA1: return None
        sh = 8 * (at & 3); m = (1 << 8 * size) - 1 << sh; old = pattern(at & ~3); new = old & ~m | r[b] << sh & m
        return n, R, f, ({at & ~3: new} if new != old else {}), S
    if op == 0x38:
        x, y, k = r[a], r[b], w & 0x3cf
        if k == 0x306: return out(x * y)
        z = {0: x + y, 1: x + y + c, 2: x - y, 3: x & y, 4: x | y, 5: x ^ y, 8: x << (y & 31), 0x48: x >> (y & 31), 0x88: s32(x) >> (y & 31), 0xc8: x >> (y & 31) | x << 32 - (y & 31), 0xe: y if not f else x}.get(k)
        return None if z is None else out(z)
    return None
def value(rng):
    k = rng.randrange(10)
    return rng.getrandbits(32) if k < 6 else rng.choice([0, 1, M32, 0x80000000, 0x7fffffff, 0xffff, 0xffff8000]) if k < 8 else rng.randrange(-40, 40) & M32
def choose(a, w, rng):
    """Random registers, as far as WORD allows."""
    op, d, ra, rb, i = fields(w); r = [0] + [value(rng) for _ in range(31)]
    inside = lambda: rng.randrange(ARENA0 + 0x10000, ARENA1 - 0x10000, 4)
    if op in (0x38, 0x39) and rng.random() < .25: r[ra or 1] = r[rb]; r[0] = 0
    if op == 0x2f and rng.random() < .5: r[ra] = (s16(i) + rng.choice([0, 0, 1, -1])) & M32
    if 0x21 <= op <= 0x26 or 0x35 <= op <= 0x37: r[ra] = inside()
    if op in (0x11, 0x12): r[rb] = inside()        # there: words that raise an exception, should the timer be late
    if op == 0x2d: r[ra] = rng.choice(KEYS)
    if op == 0x30 and ra: r[ra] = rng.choice(KEYS)
    return r
def camera(path, runs):
    from hand import probe, close, spr, spr_write
    p = probe(); t = p.run(p.selftest, period=12); assert t.vector == 0x50, 'the timer does not work'
    p.fill(); rng = random.Random(20261225); out = open(path, 'w'); t0 = time.time(); wrong = {}; total = 0
    for a, w in WORDS.items():
        op, d, ra, rb, i = fields(w)
        if op == 9: continue                       # l.rfe: rfe.py
        for k in range(3 if w == 0 else runs):
            r = choose(a, w, rng); f, c = rng.getrandbits(1), rng.getrandbits(1); sprs = {}
            if op in (0x2d, 0x30):
                for n in KEYS: v = rng.getrandbits(32); spr_write(p, n, v); sprs[n] = v
            if a in LIVE: r[LIVE[a][0]] = spr(p, LIVE[a][1])
            if a == 0x10037c: r[18] = 0x5001d
            store = 0x35 <= op <= 0x37
            at = r[ra] & ~3 if store else 0
            scan = (0, 0) if not store else (ARENA0, ARENA1 - ARENA0) if k < 2 else (max(ARENA0, at - 0x8000), 0x10000)
            regs = list(r); regs[9] = r[9] or 4
            r[9] = regs[9]
            x = p.run(a, regs, period=1, sled=7, flags=f << 9 | c << 10, scan=scan); total += 1
            after = {n: spr(p, n) for n in KEYS} if op in (0x2d, 0x30) else {}
            seen = dict(a=a, r=r, f=f, c=c, sprs=sprs, vector=x.vector, epc=x.epc, regs={n: x.regs[n] for n in range(1, 32) if x.regs[n] != r[n]}, flag=x.flag, carry=x.carry, changes=x.changes, n=x.changed, after=after)
            out.write(json.dumps(seen) + '\n')
            if fits(w, seen) is False: wrong[a] = wrong.get(a, 0) + 1
    out.close(); print(f'{total} runs in {time.time() - t0:.0f} s')
    for a, n in wrong.items(): print(f'{a:#x} NOT AS LISTED in {n} runs: {TEXT[a][:60]}')
    close(p)
def fits(w, e):
    """Does WORD explain the run? None: cannot say."""
    sprs = {int(k): v for k, v in e['sprs'].items()}
    z = act(w, e['a'], e['r'], e['f'], e['c'], sprs)
    if z is None: return None
    n, R, f, W, S = z
    if (n, bool(f)) != (e['epc'], bool(e['flag'])) or e['vector'] != 0x50: return False
    if {k: v for k, v in R.items() if e['r'][k] != v} != {int(k): v for k, v in e['regs'].items()}: return False
    if {x: y for x, y in e['changes']} != W: return False
    if e['after'] and {**sprs, **{k: v for k, v in S.items() if k in sprs}} != {int(k): v for k, v in e['after'].items()}: return False
    return True if not S or all(k in sprs for k in S) else None if not e['after'] else None
def others(w):
    """Instructions near WORD: one or two fields changed, or any one or two bits."""
    seen = {w}; op, d, a, b, i = fields(w)
    def new(x):
        if x not in seen: seen.add(x); return True
    for j in range(32):
        for k in range(j, 32):
            x = w ^ 1 << j ^ (1 << k if k != j else 0)
            if new(x): yield x
    base = [o << 26 for o in (5, 6, 0x11, 0x12, *range(0x21, 0x31), 0x35, 0x36, 0x37, 0x38, 0x39)]
    for o in base:
        for x in [o | w & 0x3ffffff] + [o | d << 21 | a << 16 | v for v in (0, 1, 3, 4, 0xff, 0xffff, 0xfffc)] + [o | d << 21 | v for v in (0, 1, 3, 4)] + ([o | w & 0x3fff800 | k for k in (0, 1, 2, 3, 4, 5, 8, 0x48, 0x88, 0xc8, 0x306)] if o >> 26 == 0x38 else []):
            if new(x): yield x
    for o in (0x27, 0x29, 0x2a, 0x2b, 0x2c):         # any operand register, with a small number
        for ra in range(32):
            for v in (0, 1, 2, 3, 4, 7, 8, 15, 0xff, 0xffff, 0xfffc):
                if new(o << 26 | d << 21 | ra << 16 | v): yield o << 26 | d << 21 | ra << 16 | v
    for sh in (21, 16, 11):
        for v in range(32):
            x = w & ~(31 << sh) | v << sh
            if new(x): yield x
    if op in (6, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2f) or 0x21 <= op <= 0x26:
        for v in range(0x10000):
            x = w & 0xffff0000 | v
            if new(x): yield x
def look(path):
    runs = {}
    for l in open(path): e = json.loads(l); runs.setdefault(e['a'], []).append(e)
    clear, ok = 0, 0
    for a, w in WORDS.items():
        if a not in runs: continue
        v = [fits(w, e) for e in runs[a]]
        if False in v: print(f'{a:#x} WRONG in {v.count(False)} of {len(v)}: {TEXT[a][:50]}'); w = None
        elif None in v: print(f'{a:#x} cannot be judged in {v.count(None)} of {len(v)}: {TEXT[a][:50]}')
        else: ok += 1
        same = [x for x in others(WORDS[a]) if all(fits(x, e) for e in runs[a])]
        if w is None: print('     fits instead:', ' '.join(f'{x:08x}' for x in same[:6]), f'({len(same)})')
        elif same: print(f'{a:#x} {w:08x} {TEXT[a][:34]!r}: also {len(same)}: ' + ' '.join(f'{x:08x}' for x in same[:5]))
        else: clear += 1
    print(f'{len(runs)} words run, {ok} as listed in every run; {clear} of them fit nothing else that was tried')
if __name__ == '__main__': camera(sys.argv[2], int((sys.argv + [16])[3])) if sys.argv[1] == 'run' else look(sys.argv[2])
