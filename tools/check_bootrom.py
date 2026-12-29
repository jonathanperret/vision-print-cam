#!/usr/bin/env python3
"""Checks that docs/hardware/soc/bootrom.md leaves out no routine and no register of the BootROM; exit status 1 if it does.

    python3 tools/check_bootrom.py

Routines: every target of a call in dumps/bootrom.bin, every address of code held in its tables, and what follows a return.
Registers: those that check_registers.py finds in the ROM. It checks names, not what the pseudocode says.
"""
import re, struct, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROM = (HERE.parent / 'dumps' / 'bootrom.bin').read_bytes()
BASE, CODE, TABLES, END = 0x100000, 0x100400, 0x1060cc, 0x10690c
word = lambda a: struct.unpack_from('<I', ROM, a - BASE)[0]

routines, after, jumps = set(), set(), set()
for a in range(CODE, TABLES, 4):
    w = word(a)
    target = a + ((w & 0x3ffffff ^ 0x2000000) - 0x2000000) * 4
    if w >> 26 == 1:                                    # l.jal
        routines.add(target)
    if w and w >> 26 in (0, 3, 4):                      # l.j, l.bnf, l.bf
        jumps.add(target)
    if w == 0x44004800:                                 # l.jr r9: what follows it, past the words of zeros
        b = a + 4
        while b < TABLES and word(b) == 0:
            b += 4
        if b < TABLES:
            after.add(b)
for a in range(TABLES, END, 4):
    if CODE <= word(a) < TABLES and word(a) % 4 == 0:
        routines.add(word(a))
routines |= after - jumps                                # one that is jumped to is the rest of the routine before
text = (HERE.parent / 'docs/hardware/soc/bootrom.md').read_text()
named = {int(x, 16) for x in re.findall(r'0x(10[0-9a-f]{4})', text)}
missing = sorted(routines - named)
print(f'{len(routines)} routines, {len(missing)} not on the page', *(f'0x{a:x}' for a in missing))

listed = subprocess.run([sys.executable, HERE / 'check_registers.py', 'list'], capture_output=True, text=True, check=True).stdout
rom = {m[1] for line in listed.splitlines() if (m := re.match(r'\s*([0-9a-f]{4})\b(.*)', line)) and 'BootROM' in m[2]}
absent = sorted(r for r in rom if not re.search(rf'\b(0x)?{r}\b', text))
print(f'{len(rom)} registers, {len(absent)} not on the page', *absent)
sys.exit(bool(missing or absent or not rom))
