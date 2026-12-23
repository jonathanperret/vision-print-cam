#!/usr/bin/env python3
"""Rebuild everything in re/ that is derived: the three application images, their disassembly, and the function index.

    python3 re/prepare.py        (needs the toolchain's objdump, see AGENTS.md)

stock-211646 = dumps/stock-flash.bin                                  (this camera)
vision       = Action_Digital_Kids_Camera_DOOM/dumps/flash.bin         (Action Vision, no printer)
silver       = Action_Digital_Kids_Camera_DOOM/dumps/stock-silvergear.bin (Silvergear print camera)
"""
import pickle, re, struct, subprocess, sys
from pathlib import Path
RE = Path(__file__).resolve().parent
ROOT = RE.parent
OBJDUMP = ROOT / 'appotech-sdk/toolchain/install/bin/or1k-appotech-elf-objdump'
IMAGES = {'stock-211646': ROOT / 'dumps/stock-flash.bin',
          'vision': ROOT / 'Action_Digital_Kids_Camera_DOOM/dumps/flash.bin',
          'silver': ROOT / 'Action_Digital_Kids_Camera_DOOM/dumps/stock-silvergear.bin'}
sys.path.insert(0, str(RE))
import fmatch

def strict(body):
    return tuple(re.sub(r'l\.ori (r\d+),\1,0x[0-9a-f]+$', r'l.ori \1,\1,DLO', t) if i > 0 and body[i - 1].endswith(',D') else t
                 for i, t in enumerate(body))

funcs, index = {}, {}
for name, path in IMAGES.items():
    data = path.read_bytes()
    load, start, count = struct.unpack_from('<III', data, 0x20)   # BLDR header: load address, first sector, sector count
    assert load == 0x02000000, hex(load)
    (RE / f'{name}-app.bin').write_bytes(data[start * 512:(start + count) * 512])
    with open(RE / f'{name}.dis', 'w') as out:
        subprocess.run([OBJDUMP, '-D', '-b', 'binary', '-m', 'or1k', '-EL', '--adjust-vma=0x02000000', RE / f'{name}-app.bin'],
                       stdout=out, check=True)
    f = fmatch.funcs(fmatch.load(str(RE / name)))
    funcs[name] = {s: fmatch.norm(b, s) for s, b in f.items()}
    index[name] = {}
    for s, b in funcs[name].items():
        index[name].setdefault(strict(b), []).append(s)
    print(f'{name}: app at flash 0x{start * 512:x}, {count * 512} bytes, {len(f)} functions')
pickle.dump(funcs, open(RE / 'funcs.pkl', 'wb'))
pickle.dump(index, open(RE / 'idx.pkl', 'wb'))
