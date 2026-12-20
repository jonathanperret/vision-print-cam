#!/usr/bin/env python3
"""Size of each trimmed WAD by category. Usage: breakdown.py trimmed/E1M*.wad"""
import sys, re
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from waddir import rd
import os
LIMIT = 0x180000 - 16
MAP = ('THINGS','LINEDEFS','SIDEDEFS','VERTEXES','SEGS','SSECTORS','NODES','SECTORS','REJECT','BLOCKMAP')
print(f'limit {LIMIT}')
for p in sys.argv[1:]:
    L = rd(p); cat = {}; sec = None; big = []
    for n, b in L:
        if n in('S_START','P1_START','F1_START','F_START','P_START') : sec = {'S_START':'sprites','P1_START':'patches','P_START':'patches','F1_START':'flats','F_START':'flats'}[n]; continue
        if n in('S_END','P1_END','P_END','F1_END','F_END'): sec = None; continue
        if re.fullmatch(r'E\dM\d', n): c = 'map'
        elif n in MAP: c = 'map'
        elif sec: c = sec
        elif n.startswith('DS'): c = 'sounds'
        elif n in ('TEXTURE1','PNAMES','TEXCOLS','COLPOOL','COLRUNS'): c = 'texture tables'
        else: c = 'other'
        cat[c] = cat.get(c, 0) + len(b)
        if c == 'other' and len(b) > 20000: big.append((n, len(b)))
    size = os.path.getsize(p)
    over = size - LIMIT
    print(f'{os.path.basename(p)}: {size}  {"OVER by %d" % over if over > 0 else "fits, %d spare" % -over}  ', {k: v for k, v in sorted(cat.items())}, 'dir+pad', size - sum(cat.values()), 'big other', big)
