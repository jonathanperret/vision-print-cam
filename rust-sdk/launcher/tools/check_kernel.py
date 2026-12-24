#!/usr/bin/env python3
"""Checks the kernel's image: that it is on its own, and which registers it writes.

    python3 tools/check_kernel.py build/kernel-linked.elf build/kernel.disasm

The kernel is linked by itself, so a name it lacks already stopped the link. Here: every address in its code and constants that is in the RAM
is its own, apart from the few below, and every register it writes is in the list.
"""
import re
import sys
from elftools.elf.elffile import ELFFile

# Where each was found: the stock firmware's routine, or what it is.
WRITES = {
    0x8840: '0205c3b8', 0x9280: '0205c3c4', 0x8344: '0205c3d0', 0x8100: '0205c3e8', 0x8080: '0205c3f8', 0x80c0: '0205c3f8', 0x8040: '0205c408 0205c488',
    0x8000: 'PA2 low',
    0x9880: '0205c494', 0x9884: '0205c4cc', 0x9888: '0205c4bc', 0x988c: '0205c628', 0x9890: '0205c7c8', 0x9894: '0205c7e4', 0x9898: '0205c608', 0x989c: '0205c610',
    0x88e0: '0202a8dc: the power chip', 0x88ec: '0202a668, the same',
    0x880c: '02027f6c 02027f88: the watchdog', 0x8858: 'the clock', 0x885c: 'the clock', 0xa004: 'USB pull-up',
    0x181c: 'caches', 0x180c: 'the same', 0x1814: 'the same', 0x1800: 'the same', 0x2000: 'the same'}
# Not the kernel's: the RAM's limits and the second 4 KB of the emptying of the data cache (kernel_jump).
OTHERS = {0x02000000, 0x02001000, 0x02400000}

problems = []
with open(sys.argv[1], 'rb') as f:
    elf = ELFFile(f)
    symbols = {s.name: s['st_value'] for s in elf.get_section_by_name('.symtab').iter_symbols()}
    start, end = symbols['__kernel_start'], symbols['__kernel_end']
    for s in elf.iter_sections():
        if s['sh_flags'] & 2 and s['sh_size'] and not start <= s['sh_addr'] <= s['sh_addr'] + s['sh_size'] <= end:
            problems.append(f'{s.name} is outside {start:#x}..{end:#x}')
        if s['sh_flags'] & 2 and s['sh_type'] != 'SHT_NOBITS' and s.name != '.text':
            d = s.data()
            for at in range(0, len(d) - 3, 4):
                word = int.from_bytes(d[at:at + 4], 'little')
                if 0x02000000 <= word <= 0x02400000 and not start <= word < end and word not in OTHERS:
                    problems.append(f'{s.name}+{at:#x}: address {word:#x}')

    # The clock change waits inside one line of the instruction cache, while the RAM does not answer (../jt5295/src/clock.rs).
    at = symbols['clock_down_critical']
    text = elf.get_section_by_name('.text')
    block = text.data()[at - text['sh_addr']:][:28].hex()
    if at % 32 or block != '5c2820c2583020c2f401809cffff849c000024bcfeffff1300000015':
        problems.append(f'the clock change at {at:#x} is not whole in a cache line, or not as it was: {block}')

high, written = {}, set()
for line in open(sys.argv[2]):
    m = re.match(r'\s*([0-9a-f]+):\s+(\S+)\s*(\S*)', line)
    if not m:
        high = {}                                       # another function
        continue
    at, name, operands = int(m[1], 16), m[2], m[3].split(',')
    if name in ('l.j', 'l.jal', 'l.bf', 'l.bnf') and not start <= int(operands[0], 16) < end:
        problems.append(f'{at:x}: goes to {operands[0]}')
    elif name == 'l.movhi':
        high[operands[0]] = value = int(operands[1], 0) << 16
        if 0x0200 <= value >> 16 < 0x0240 and not start & ~0xffff <= value < end and value not in OTHERS:
            problems.append(f'{at:x}: address {value:#x}')
        continue
    elif name in ('l.ori', 'l.addi') and operands[1] in high:
        value = high[operands[1]] + int(operands[2], 0)
        if 0x02000000 <= value <= 0x02400000 and not start <= value <= end and value not in OTHERS:
            problems.append(f'{at:x}: address {value:#x}')
    elif (m := re.search(r'(-?\d+)\((r\d+)\)', line)) and m[2] in high:
        value = high[m[2]] + int(m[1])
        if 0x02000000 <= value <= 0x02400000 and not start <= value < end:
            problems.append(f'{at:x}: address {value:#x}')
    elif name == 'l.mtspr':
        register = int(operands[2], 0)
        written.add(register)
        if operands[0] != 'r0' or register not in WRITES:
            problems.append(f'{at:x}: writes register {operands}, not in the list')
    if name not in ('l.sw', 'l.sb', 'l.sh') and not name.startswith('l.sf'):
        high.pop(operands[0], None)                     # something else is in it now
print(f'kernel: {start:#x}..{end:#x}, {len(written)} registers written')
for register in sorted(set(WRITES) - written):
    print(f'  {register:#x} is in the list but not written')
print('\n'.join('PROBLEM: ' + p for p in problems) or 'problems: none')
sys.exit(bool(problems))
