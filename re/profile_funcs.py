#!/usr/bin/env python3
"""Fold a PC profile of the stock firmware (from `VPC_PROFILE_OUT=FILE vpcemu-rs stock --profile ...`, lines "pc count")
into functions of re/stock-211646.dis (function starts = l.jal targets, as fmatch.py finds them).

    python3 re/profile_funcs.py FILE [N]      the N (default 30) functions with most samples
"""
import bisect, os, re, sys

RE = os.path.dirname(os.path.abspath(__file__))
starts = set()
for line in open(os.path.join(RE, 'stock-211646.dis')):
    m = re.search(r'\tl\.jal 0x([0-9a-f]+)$', line)
    if m:
        starts.add(int(m.group(1), 16))
starts = sorted(starts)
counts = {}
total = 0
for line in open(sys.argv[1]):
    pc, n = line.split()
    pc, n = int(pc, 16), int(n)
    total += n
    if 0x02000000 <= pc < 0x02080000:
        i = bisect.bisect_right(starts, pc) - 1
        key = '%08x' % starts[i] if i >= 0 else 'app?'
    elif pc < 0x10000:
        key = 'sram %04x' % (pc & ~0xff)
    else:
        key = 'other %08x' % pc
    counts[key] = counts.get(key, 0) + n
for key, n in sorted(counts.items(), key=lambda kv: -kv[1])[:int(sys.argv[2]) if len(sys.argv) > 2 else 30]:
    print('%-16s %6d  %5.1f %%' % (key, n, 100.0 * n / total))
