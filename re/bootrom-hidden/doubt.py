#!/usr/bin/env python3
"""Which words of listing.txt the camera's runs cannot tell from another instruction. No camera: every run of history.jsonl that gives registers is
done again in a small model of the CPU, with other instructions put at one address; those that still agree with every run are printed.

    python3 re/bootrom-hidden/doubt.py [ADDRESS ...]
    python3 re/bootrom-hidden/doubt.py --steps      for each of STEPS, one step on the camera, what the listing and the others would give:
                                                    hand.steps(p, ADDRESS, over={REGISTER: VALUE}, fl=0x200 if F1, stop=lambda e: e != ADDRESS, scan=(0, 0))

The others tried: every register, the other operations, shifts, compares, loads and sizes, the constants that fit. Not every word there is."""
import collections
import json
import re
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / 'emu/tools'))
import hidden_rom

M32 = 0xffffffff
ROM = (ROOT / 'dumps/bootrom.bin').read_bytes()
WORDS = {a: w for a, w, _, _ in hidden_rom.words()}
SPRS = {0x8848: 0x01000003, 0x8850: 0x13000001, 0x9000: 0x01115084, 0x8878: 0x7fff, 0x8808: 0}
BACK = 0x020001c0
s32 = lambda v: v - (1 << 32) if v >> 31 else v
s16 = lambda v: v - (1 << 16) if v >> 15 & 1 else v


class Other(Exception):
    """Something the model does not have: the run is left out, or the other instruction refused."""


class Cpu:
    def __init__(self, pc, r, f):
        self.pc, self.r, self.f, self.c, self.mem, self.spr = pc, list(r), f, None, {}, dict(SPRS)

    def copy(self):
        n = Cpu.__new__(Cpu)
        n.pc, n.r, n.f, n.c, n.mem, n.spr = self.pc, list(self.r), self.f, self.c, dict(self.mem), dict(self.spr)
        return n

    def load(self, a):
        if a & 3:
            raise Other('unaligned')
        if a in self.mem:
            return self.mem[a]
        if 0x02000000 <= a < 0x02400000:
            return 0x08000000 | (a - 0x02000000) >> 2
        if 0x100400 <= a < 0x104800 + 0x2000 and a - 0x100000 + 4 <= len(ROM):
            return struct.unpack_from('<I', ROM, a - 0x100000)[0]
        if 0x100000 <= a < 0x100400 or a < 0x10000:
            return 0
        raise Other('address')

    def step(self, w=None):
        pc, r = self.pc, self.r
        if w is None:
            w = WORDS.get(pc)
            if w is None:
                if not 0x100400 <= pc < 0x100000 + len(ROM):
                    raise Other('outside')
                w = struct.unpack_from('<I', ROM, pc - 0x100000)[0]
        op, d, a, b, k = w >> 26, w >> 21 & 31, w >> 16 & 31, w >> 11 & 31, w & 0xffff
        A, B, to, v = r[a], r[b], pc + 4, None
        if op in (0, 1, 3, 4):
            away = (w & 0x3ffffff) - ((w & 0x2000000) << 1)
            if op == 1:
                r[9] = pc + 4
            if op < 2 or (op == 4) == bool(self.f):
                to = pc + 4 * away
        elif op == 5:
            pass
        elif op in (0x11, 0x12):
            to = B
            if op == 0x12:
                r[9] = pc + 4
        elif op == 6:
            if w >> 16 & 1:
                raise Other('macrc')
            v = k << 16
        elif op == 0x27:
            t = A + (s16(k) & M32)
            v, self.c = t & M32, t >> 32
        elif op == 0x29:
            v = A & k
        elif op == 0x2a:
            v = A | k
        elif op == 0x2b:
            v = A ^ (s16(k) & M32)
        elif op == 0x2e:
            n, kind = w & 31, w >> 6 & 3
            v = [A << n, A >> n, s32(A) >> n, A >> n | A << 32 - n][kind] & M32
        elif op == 0x38:
            kind, n = w & 15, B & 31
            if w & 0x3c0 and kind != 8:
                kind = (kind, w >> 6 & 15)
            if kind == 0:
                t = A + B
                v, self.c = t & M32, t >> 32
            elif kind == 2:
                v, self.c = A - B & M32, int(A < B)
            elif kind in (3, 4, 5):
                v = A & B if kind == 3 else A | B if kind == 4 else A ^ B
            elif kind == (6, 12):
                v = A * B & M32
            elif kind == 8:
                v = [A << n, A >> n, s32(A) >> n, A >> n | A << 32 - n][w >> 6 & 3] & M32
            elif kind == 12:
                v = s16(A & 0xffff) & M32
            elif kind == (12, 1):
                v = (A & 0xff ^ 0x80) - 0x80 & M32
            elif kind == (12, 2):
                v = A & 0xffff
            elif kind == (12, 3):
                v = A & 0xff
            elif kind == 14:
                v = A if self.f else B
            else:
                raise Other(f'{w:08x}')
        elif op in (0x39, 0x2f):
            if op == 0x2f:
                B = s16(k) & M32
            x, y = (s32(A), s32(B)) if d & 8 else (A, B)
            self.f = int({0: A == B, 1: A != B, 2: x > y, 3: x >= y, 4: x < y, 5: x <= y}[d & 7])
        elif 0x21 <= op <= 0x26:
            at = A + s16(k) & M32
            size = 4 if op < 0x23 else 1 if op < 0x25 else 2
            if at % size:
                raise Other('unaligned')
            v = self.load(at & ~3) >> 8 * (at & 3) & (1 << 8 * size) - 1
            if op == 0x24:
                v = (v ^ 0x80) - 0x80 & M32
            elif op == 0x26:
                v = s16(v) & M32
        elif op in (0x35, 0x36, 0x37):
            at = A + s16(d << 11 | w & 0x7ff) & M32
            size = {0x35: 4, 0x36: 1, 0x37: 2}[op]
            if at % size:
                raise Other('unaligned')
            m = ((1 << 8 * size) - 1) << 8 * (at & 3)
            self.mem[at & ~3] = self.load(at & ~3) & ~m | B << 8 * (at & 3) & m
        elif op == 0x2d:
            v = self.spr.get((A | k) & 0xffff, 0)
        elif op == 0x30:
            self.spr[(A | d << 11 | w & 0x7ff) & 0xffff] = B
        else:
            raise Other(f'{w:08x}')
        if v is not None:
            r[d] = v
        self.pc = to


def preset(k=0):
    return [0] + [0x02100000 + (n if k == 0 else 32 - n) * 0x10100 for n in range(1, 32)]


def value(t):
    """What rn() of trace.py wrote."""
    m = re.fullmatch(r'M\[(.*)\]', t)
    if m:
        return 0x08000000 | (value(m[1]) - 0x02000000) >> 2
    m = re.fullmatch(r'r(\d+)([+-]0x[0-9a-f]+)?', t)
    return 0x02100000 + int(m[1]) * 0x10100 + int(m[2] or '0', 16) if m else int(t, 16)


def runs():
    seen = set()
    for line in (HERE / 'history.jsonl').open():
        j = json.loads(line)
        x, raw = j.get('result'), j.get('raw') or ''
        carry = None
        if isinstance(x, dict) and 'v' in x:
            # 0x50: the timer; 0x70: a return into the pattern, an illegal instruction, with r9 as the run was given it
            if x['v'] != 0x50 and not (x['v'] == 0x70 and 0x02100000 <= x['epc'] < 0x02300000):
                continue
            at, k, fl = (int(t, 16) for t in j['key'].split('/'))
            regs, f = preset(k), int(fl != 0)
            after = list(regs)
            for n, (_, v) in x['d'].items():
                after[int(n)] = v
            stop, flag, carry, mem = x['epc'], x['sr'] >> 9 & 1, x['sr'] >> 10 & 1, dict(x['ch']) if x['n'] <= 8 else None
        else:
            m = re.match(r'(1\w{5}) F(\d) (?:period|step) \d+ over (None|\{.*?\}): [57]0@([0-9a-f]+) F(\d) ?(.*)', raw)
            if not m:
                continue
            at, f, regs, stop, flag, mem = int(m[1], 16), int(m[2]), preset(), int(m[4], 16), int(m[5]), {}
            for n, v in (eval(m[3], {}) or {}).items():
                regs[n] = v & M32
            after = list(regs)
            for t in m[6].split():
                n, v = re.fullmatch(r'(r\d+|\[.*?\])=(.*)', t).groups()
                if n[0] == 'r':
                    after[int(n[1:])] = value(v)
                else:
                    mem[value(n[1:-1])] = value(v)
            if len(mem) >= 8:
                mem = None
        if stop >> 16 != 0x10 and not 0x02100000 <= stop < 0x02300000:
            continue            # stopped before the jump
        key = (at, tuple(regs), f, stop, tuple(after), flag, carry)
        if key not in seen:
            seen.add(key)
            yield at, regs, f, stop, after, flag, carry, mem


def agrees(cpu, run, at=None, word=None):
    """Does the run come by the place where the camera's was stopped, in the same state? `word`: what is at `at`. Gives also the states at each address."""
    _, _, _, stop, after, flag, carry, mem = run
    before = []
    for _ in range(60):
        if cpu.pc == stop and cpu.r == after and cpu.f == flag and (carry is None or cpu.c is None or cpu.c == carry):
            if mem is None or {a: v for a, v in cpu.mem.items() if 0x02100000 <= a < 0x02300000 and v != 0x08000000 | (a - 0x02000000) >> 2} == mem:
                return True, before
        if at is None:
            before.append(cpu.copy())
        try:
            cpu.step(word if cpu.pc == at else None)
        except Other:
            return False, before
        cpu.r[0] = 0
    return False, before


def name(w, pc=0):
    op, d, a, b, k = w >> 26, w >> 21 & 31, w >> 16 & 31, w >> 11 & 31, w & 0xffff
    C = {0: 'eq', 1: 'ne', 2: 'gtu', 3: 'geu', 4: 'ltu', 5: 'leu', 10: 'gts', 11: 'ges', 12: 'lts', 13: 'les'}
    S = ('sll', 'srl', 'sra', 'ror')
    if op in (0, 1, 3, 4):
        return ('l.j', 'l.jal', '', 'l.bnf', 'l.bf')[op] + f' {pc + 4 * ((w & 0x3ffffff) - ((w & 0x2000000) << 1)):x}'
    if op == 5: return 'l.nop'
    if op in (0x11, 0x12): return f'l.{"jr" if op == 0x11 else "jalr"} r{b}'
    if op == 6: return f'l.movhi r{d},{k:#x}'
    if op in (0x27, 0x29, 0x2a, 0x2b): return f'l.{ {0x27: "addi", 0x29: "andi", 0x2a: "ori", 0x2b: "xori"}[op]} r{d},r{a},{s16(k) if op == 0x27 else hex(k)}'
    if op == 0x2e: return f'l.{S[w >> 6 & 3]}i r{d},r{a},{w & 31}'
    if op == 0x2f: return f'l.sf{C[d]}i r{a},{s16(k)}'
    if op == 0x39: return f'l.sf{C[d]} r{a},r{b}'
    if 0x21 <= op <= 0x26: return f'l.{("lwz", "lws", "lbz", "lbs", "lhz", "lhs")[op - 0x21]} r{d},{s16(k)}(r{a})'
    if 0x35 <= op <= 0x37: return f'l.{("sw", "sb", "sh")[op - 0x35]} {s16(d << 11 | w & 0x7ff)}(r{a}),r{b}'
    if op == 0x38:
        kind = w & 15
        if kind == 8: return f'l.{S[w >> 6 & 3]} r{d},r{a},r{b}'
        if kind == 12: return f'l.{("exths", "extbs", "exthz", "extbz")[w >> 6 & 3]} r{d},r{a}'
        return f'l.{ {0: "add", 2: "sub", 3: "and", 4: "or", 5: "xor", 6: "mul", 14: "cmov"}[kind]} r{d},r{a},r{b}'
    return f'{w:08x}'


THREE = [0, 2, 3, 4, 5, 0x306, 8, 0x48, 0x88, 0xc8, 14]


def others(w, states):
    """Instructions of the same sort as `w`, which the runs come to in `states`."""
    op, d, a, b, k = w >> 26, w >> 21 & 31, w >> 16 & 31, w >> 11 & 31, w & 0xffff
    values = []
    for s in states:
        n = s.copy()
        n.step(w)
        values.append(n.r[d])
    if op in (0, 3, 4):
        return [o << 26 | w & 0x3ffffff for o in (0, 3, 4)] + [0x15000000]
    if op == 0x11:
        return [op << 26 | n << 11 for n in range(32)] + [0x24000000]
    if op in (0x2f, 0x39):
        kinds = [c << 21 for c in (0, 1, 2, 3, 4, 5, 10, 11, 12, 13)]
        numbers = {k, k + 1 & 0xffff, k - 1 & 0xffff, *range(9)}
        return [0x2f << 26 | c | r << 16 | n for c in kinds for r in range(32) for n in numbers] + [0x39 << 26 | c | x << 16 | y << 11 for c in kinds for x in range(32) for y in range(32)]
    if op in (0x35, 0x36, 0x37):
        return [o << 26 | w & 0x3ff07ff | n << 11 for o in (0x35, 0x36, 0x37) for n in range(32)]
    out = []
    if 0x21 <= op <= 0x26:
        out += [o << 26 | w & 0x3ffffff for o in range(0x21, 0x27)]
    for n in range(32):
        x, v = [s.r[n] for s in states], values
        head = d << 21 | n << 16
        out.append(0x27 << 26 | head | v[0] - x[0] & 0xffff)
        out.append(0x2b << 26 | head | (v[0] ^ x[0]) & 0xffff)
        on = off = 0
        for p, q in zip(x, v):
            on |= p & q
            off |= p & ~q
        free = ~(on | off) & 0xffff
        out += [0x29 << 26 | head | m for m in {on & 0xffff, (on | free) & 0xffff, (on | free & 0xff) & 0xffff, (on | free & 3) & 0xffff, (on | free & 1) & 0xffff}]
        need = 0
        for p, q in zip(x, v):
            need |= q & ~p
        out += [0x2a << 26 | head | need & 0xffff]
        out += [0x2e << 26 | head | kind << 6 | m for kind in range(4) for m in range(32)]
        out += [0x38 << 26 | head | 0xc | e << 6 for e in range(4)]
        out += [0x38 << 26 | head | m << 11 | o for m in range(32) for o in THREE]
    out.append(6 << 26 | d << 21 | values[0] >> 16)
    return out


# one step each: address, flag, registers. The values have ones where the runs' registers never had any. Not further than one step from 0x100334 and
# 0x100338: 0x10033c writes r3 to the clocks' register 0x8850 (r3 = 13000001 is what it held)
STEPS = [(0x10017c, 0, {4: 0x9aa5e3ff}), (0x1001a4, 0, {4: 0x9aa5e3ff}), (0x100198, 0, {4: 0x80000005}), (0x100388, 0, {14: 0xffffffff}),
         (0x1003a0, 0, {14: 0xffffffff}), (0x10039c, 0, {14: 0x80000005}), (0x1003fc, 0, {14: 0x80000005}), (0x1003d0, 0, {2: 0xf0000001}),
         (0x1003d8, 0, {24: 0x9aa5ffff}), (0x100338, 0, {22: 0x9aa5ffff, 3: 0x13000001}), (0x100380, 0, {1: 0x9aa5ffff}), (0x100334, 0, {3: 0x12345677, 4: 0xfedcba9d}),
         (0x1000f4, 0, {4: 0}), (0x100130, 0, {4: 4}), (0x1000fc, 1, {}), (0x100134, 1, {}),
         (0x10010c, 1, {}), (0x10011c, 1, {}), (0x10012c, 1, {}), (0x100144, 1, {}), (0x100154, 1, {})]


def one_step(at, f, over, word):
    s = Cpu(at, [over.get(n, v) for n, v in enumerate(preset())], f)
    before = list(s.r)
    try:
        s.step(word)
    except Other:
        return 'refused'
    return ' '.join([f'at {s.pc:x} F{s.f}'] + [f'r{n}={v:#x}' for n, v in enumerate(s.r) if v != before[n]])


def main():
    all_runs, left = [], 0
    states = collections.defaultdict(list)
    for run in runs():
        ok, before = agrees(Cpu(run[0], run[1], run[2]), run)
        if not ok:
            left += 1
            continue
        all_runs.append(run)
        for s in before:
            if s.pc in WORDS:
                states[s.pc].append((s, run))
    print(f'{len(all_runs)} different runs agree with the listing in this model, {left} are left out (what they do is not in it)')
    if sys.argv[1:] == ['--steps']:
        for at, f, over in STEPS:
            here = states[at]
            results = collections.defaultdict(list)
            for o in dict.fromkeys(others(WORDS[at], [s for s, _ in here])):
                if o != WORDS[at] and all(agrees(s.copy(), run, at, o)[0] for s, run in here):
                    results[one_step(at, f, over, o)].append(name(o, at))
            want = one_step(at, f, over, WORDS[at])
            print(f'{at:x} F{f} ' + ' '.join(f'r{n}={v:#x}' for n, v in over.items()) + f': {name(WORDS[at], at)} gives {want}; the same: '
                  + (', '.join(results.pop(want, [])[:6]) or 'none'))
            print('    others: ' + '; '.join(f'{k}: {v[0]}' for k, v in sorted(results.items(), key=lambda i: len(i[1][0]))[:5]) + f' ({len(results)} different results)')
        return
    asked = [int(t, 16) | 0x100000 for t in sys.argv[1:]] or [a for a, w in WORDS.items() if w]
    for at in asked:
        w, here = WORDS[at], states[at]
        if w >> 26 in (1, 9, 5, 0x2d, 0x30):
            continue            # calls: all their bits count. l.rfe, l.nop and the chip's registers: settled in other ways
        if not here:
            print(f'{at:x} {name(w, at)}: no run gives registers')
            continue
        fit = []
        for o in dict.fromkeys(others(w, [s for s, _ in here])):
            if o != w and all(agrees(s.copy(), run, at, o)[0] for s, run in here):
                fit.append(name(o, at))
        # first what differs least from the listing: the same registers
        regs = set(re.findall(r'r\d+', name(w, at)))
        fit.sort(key=lambda t: (len(set(re.findall(r'r\d+', t)) - regs), t))
        print(f'{at:x} {name(w, at)}: {len(here)} runs, {len(fit)} others fit' + (': ' + '; '.join(fit[:14]) if fit else ''), flush=True)


if __name__ == '__main__':
    main()
