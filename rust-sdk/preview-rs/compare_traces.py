#!/usr/bin/env python3
"""Compare the sensor-side and capture-side register writes of two runs of the emulator (VPCEMU_WTRACE files: time pc register
old new), e.g. preview (C) and preview-rs. Host only.

    python3 compare_traces.py C.wtrace RS.wtrace C.elf RS.elf

Kept: the registers ../../c-programs/preview/check_writes.py lists for sensor_stock.c and capture_stock.c (SENSOR, CAPTURE), every write with
its value. Capture buffer addresses (0xb060, 0xb064) are replaced by the buffer's name, found from each ELF's symbols (C: frame,
Rust: FRAME), so that the two images' different RAM layouts do not count. Three comparisons:
  1. every sensor start (from the first write after a non-capture gap up to the write that enables capture): must be equal;
  2. the whole ordered stream, with runs of the same write collapsed (a poll loop repeats them a timing-dependent number of times);
  3. the set of distinct (register, value) pairs.
"""
import difflib, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent / 'c-programs' / 'preview'))
from check_writes import SENSOR, CAPTURE  # noqa: E402
NM = HERE.parent.parent / 'appotech-sdk/toolchain/install/bin/or1k-appotech-elf-nm'
REGS = set(SENSOR) | set(CAPTURE)


def frames(elf):
    out = subprocess.run([str(NM), '-S', elf], capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        f = line.split()
        if len(f) == 4 and (f[3] == 'frame' or f[3].endswith('FRAME') and 'SNAPSHOT' not in f[3] and 'TEXT' not in f[3]):
            return int(f[0], 16)
    sys.exit('no frame buffer symbol in %s' % elf)


def load(path, elf):
    base, n, out = frames(elf), 115200, []
    names = {base: 'F0.Y', base + 76800: 'F0.VU', base + n: 'F1.Y', base + n + 76800: 'F1.VU'}
    for line in open(path):
        t, pc, reg, old, new = line.split()
        reg, new = int(reg, 16), int(new, 16)
        if reg not in REGS: continue
        value = names.get(new, '%08x' % new) if reg in (0xb060, 0xb064) else '%08x' % new
        out.append('%04x=%s' % (reg, value))
    return out


def collapse(seq):
    out = []
    for x in seq:
        if not out or out[-1] != x: out.append(x)
    return out


def starts(seq):  # a sensor start begins at the capture stop's clock-gate write and ends at its second "enable"
    result, cur = [], None
    for x in seq:
        if cur is None and x.startswith('8840='): cur = []
        if cur is not None:
            cur.append(x)
            if x.startswith('b000=') and len([y for y in cur if y.startswith('b014=') and int(y[5:], 16) & 0x80000000]) >= 3 and int(x[5:], 16) & 1:
                result.append(cur); cur = None
    return result


def main():
    a, b = load(sys.argv[1], sys.argv[3]), load(sys.argv[2], sys.argv[4])
    print('writes kept: %d (C) %d (Rust)' % (len(a), len(b)))
    sa, sb = starts(a), starts(b)
    print('sensor starts: %d (C) %d (Rust), %d writes each in C: %s' % (len(sa), len(sb), len(sa[0]) if sa else 0, [len(s) for s in sa]))
    for k, (x, y) in enumerate(zip(sa, sb)):
        print('  start %d: %s' % (k, 'identical' if x == y else 'DIFFERENT'))
        if x != y: print('\n'.join(list(difflib.unified_diff(x, y, lineterm=''))[:40]))
    ca, cb = collapse(a), collapse(b)
    diff = [l for l in difflib.unified_diff(ca, cb, 'C', 'Rust', lineterm='', n=0) if not l.startswith('@@')]
    print('collapsed stream: %d (C) %d (Rust) writes, %d differing lines' % (len(ca), len(cb), max(0, len(diff) - 2)))
    print('\n'.join(diff[:60]))
    da, db = set(a), set(b)
    print('distinct (register, value): %d (C) %d (Rust); only in C: %s; only in Rust: %s' % (len(da), len(db), sorted(da - db), sorted(db - da)))


if __name__ == '__main__':
    if len(sys.argv) != 5: sys.exit(__doc__)
    main()
