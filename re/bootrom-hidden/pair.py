# entry at A against entry at A+4 with the same registers and flag, stopped at the same place: what differs is what the instruction at A does
import sys, json
from hand import *
def presets():
    a = preset(0); b = preset(1); e = [0] + [0x02180000] * 31
    return {'up': a, 'down': b, 'same': e}
def state(p, a, regs, fl, per):
    r = p.run(a, list(regs), period=per, flags=fl, scan=ARENA)
    if r.changed: p.fill()
    open('history.jsonl','a').write(json.dumps(dict(t=time.strftime('%Y-%m-%d %H:%M:%S'),key=f'{a:x}/dep',raw=f'{a:x} F{fl>>9} period {per}, one register changed at a time: {r.vector:x}@{r.epc:x}'))+'\n')
    return (r.vector, r.epc, r.flag, r.carry, tuple(r.regs[1:9] + r.regs[10:]), tuple(r.changes))
def pair(p, a, regs, fl, periods=range(1, 4)):
    A = {}; B = {}
    for per in periods:
        s = state(p, a, regs, fl, per); A.setdefault(s[1], s)
        s = state(p, a + 4, regs, fl, per); B.setdefault(s[1], s)
    out = []
    for epc in sorted(set(A) & set(B)):
        x, y = A[epc], B[epc]
        d = []
        if x[2] != y[2]: d.append(f'flag {y[2]}->{x[2]}')
        if x[3] != y[3]: d.append(f'carry {y[3]}->{x[3]}')
        names = list(range(1, 9)) + list(range(10, 32))
        for n, u, v in zip(names, x[4], y[4]):
            if u != v: d.append(f'r{n} {rn(v)}->{rn(u)}')
        if x[5] != y[5]: d.append(f'mem {y[5]}->{x[5]}')
        out.append((epc, d))
    return out, sorted(A), sorted(B)
def dep(p, a, per=1, fl=0):
    """which registers the run from A depends on: all equal, then each one changed in turn"""
    base = [0] + [0x02180000] * 31
    b = state(p, a, base, fl, per); out = []
    for i in range(1, 32):
        if i == 9: continue
        for v in (0x02180000 + 0x4000, 0x02180000 - 0x4000):
            r = list(base); r[i] = v
            s = state(p, a, r, fl, per)
            d = []
            if s[1] != b[1]: d.append(f'stop {b[1]:x}->{s[1]:x}')
            if s[2] != b[2]: d.append(f'flag {b[2]}->{s[2]}')
            names = list(range(1, 9)) + list(range(10, 32))
            for n, u, w in zip(names, s[4], b[4]):
                if u != w and n != i: d.append(f'r{n} {w:#x}->{u:#x}')
            if s[5] != b[5]: d.append('mem')
            if d: out.append(f'r{i}{"+" if v > 0x02180000 else "-"}: ' + ', '.join(d))
    return f'base stop {b[1]:x} flag {b[2]}; ' + ' | '.join(out)
if __name__ == '__main__':
    addrs = [0x100000 | int(x, 16) for x in sys.argv[1:]]
    p = start()
    for a in addrs:
        for name, regs in presets().items():
            for fl in (0, 0x200):
                try:
                    out, ea, eb = pair(p, a, regs, fl)
                    print(f'{a:x} {name} F{fl>>9}:', '; '.join(f'@{e:x} ' + (', '.join(d) or 'same') for e, d in out) or f'no common stop {[hex(x) for x in ea]} {[hex(x) for x in eb]}', flush=True)
                except BaseException as e:
                    print(f'{a:x} {name} F{fl}: DOWN {type(e).__name__}', flush=True); close(p); p = start()
