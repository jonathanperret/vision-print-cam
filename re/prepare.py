#!/usr/bin/env python3
"""Rebuild what is derived in re/ from dumps/stock-flash.bin: the application image (stock-211646-app.bin) and its disassembly
(stock-211646.dis).

    python3 re/prepare.py        (needs the toolchain's objdump, see AGENTS.md)
"""
import struct, subprocess
from pathlib import Path
RE = Path(__file__).resolve().parent
ROOT = RE.parent
OBJDUMP = ROOT / 'appotech-sdk/toolchain/install/bin/or1k-appotech-elf-objdump'

data = (ROOT / 'dumps/stock-flash.bin').read_bytes()
load, start, count = struct.unpack_from('<III', data, 0x20)   # BLDR header: load address, first sector, sector count
assert load == 0x02000000, hex(load)
app = RE / 'stock-211646-app.bin'
app.write_bytes(data[start * 512:(start + count) * 512])
with open(RE / 'stock-211646.dis', 'w') as out:
    subprocess.run([OBJDUMP, '-D', '-b', 'binary', '-m', 'or1k', '-EL', '--adjust-vma=0x02000000', app], stdout=out, check=True)
print(f'application at flash 0x{start * 512:x}, {count * 512} bytes')
