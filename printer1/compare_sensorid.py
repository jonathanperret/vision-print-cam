#!/usr/bin/env python3
"""Compare the register write list of printer1 (emu-out/writes-by-pc.txt) with sensorid's. Host only.  python3 compare_sensorid.py"""
import re
from pathlib import Path
HERE = Path(__file__).resolve().parent
strip = lambda s: {re.sub(r'\.(part|constprop|isra|lto_priv|cold)\.\d+', '', x) for x in s}
def load(path):
    out = {}
    for line in path.read_text().split('\n')[1:]:
        f = line.split()
        if len(f) >= 6: out.setdefault(f[0], set()).add(' '.join(f[-2:]))
    return out
a, b = load(HERE / 'emu-out' / 'writes-by-pc.txt'), load(HERE.parent / 'sensorid' / 'emu-out' / 'writes-by-pc.txt')
print('registers written (emulator trace, all runs): printer1 %d, sensorid %d, both %d\n\nwritten by printer1 only:' % (len(a), len(b), len(set(a) & set(b))))
for r in sorted(set(a) - set(b)): print('  %s  %s' % (r, ', '.join(sorted(a[r]))))
print('\nwritten by sensorid only:')
for r in sorted(set(b) - set(a)): print('  %s  %s' % (r, ', '.join(sorted(b[r]))))
print('\nwritten by both, by different functions:')
for r in sorted(set(a) & set(b)):
    if strip(a[r]) != strip(b[r]):
        print('  %s  printer1 only: %s; sensorid only: %s' % (r, ', '.join(sorted(strip(a[r]) - strip(b[r]))) or '-', ', '.join(sorted(strip(b[r]) - strip(a[r]))) or '-'))
