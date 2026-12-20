#!/usr/bin/env python3
"""Build a single-map 'seed' WAD: GbaWadUtil output (all maps) -> keep one map, append the raw DS* lumps of doom1.wad."""
import re, struct, sys
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from waddir import rd
from wad_trim import write_wad
MAPLUMPS = ('THINGS','LINEDEFS','SIDEDEFS','VERTEXES','SEGS','SSECTORS','NODES','SECTORS','REJECT','BLOCKMAP')
full, raw, mp, out = sys.argv[1:5]
res = []; cur = None
for n, b in rd(full):
    if re.fullmatch(r'E\dM\d', n):
        cur = n
        if n == mp: res.append([n, b])
        continue
    if cur and n in MAPLUMPS:
        if cur == mp: res.append([n, b])
        continue
    cur = None; res.append([n, b])
res += [[n, b] for n, b in rd(raw) if n.startswith('DS')]
print(out, write_wad(out, res))
