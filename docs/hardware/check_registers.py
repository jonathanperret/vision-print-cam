#!/usr/bin/env python3
"""Lists the special registers (SPRs) that code reads and writes, and compares them with soc/registers.md.

    python3 docs/hardware/check_registers.py                 what soc/registers.md lacks; exit status 1 if anything
    python3 docs/hardware/check_registers.py list            every register found, with who uses it
    python3 docs/hardware/check_registers.py where 9268 ...  every access to these registers, with its address
    python3 docs/hardware/check_registers.py unresolved      accesses whose register number could not be worked out

It needs only Python and the files of this repository. Code read: the BootROM (dumps/bootrom.bin) with its hidden first KiB from
re/bootrom-hidden/listing.txt, the stock firmware's bootstrap and application (dumps/stock-flash.bin), the committed programs that hold our drivers
(PROGRAMS below), and the assembly and register numbers in the drivers' sources (SOURCES).

How it finds a number: it decodes the few instructions that build one (l.movhi, l.ori, l.addi, l.add, moves) and follows the values down each
function, one instruction after the other, without following branches. So a number set in one branch may be taken for the other, and one that comes
from memory or from an argument is not found: `unresolved` lists those. A base with a variable added is shown as `base+`; the ranges such accesses
cover are in INDEXED below, read by hand.

The reference is taken from the first column of the tables: `a`, or `a`-`b` for every fourth number from a to b.
"""
import re, struct, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
REFERENCE = HERE / 'soc' / 'registers.md'
# Numbers of our programs that look like a register and are not: constants, bounds of a range (833c, 83bc), values for the codec (a014, c19c), half of a
# PLL value (8800), the start of a loop that never uses it (9848), and data of the camera application that reads like an instruction (0a02, 1082; 00f0 in the webcam's USB description).
NOT_REGISTERS = {0x00f0, 0x0a02, 0x0c61, 0x1082, 0x76b0, 0x833c, 0x83bc, 0x8800, 0x9848, 0xa014, 0xc19c}
# Registers that code reaches through a table or a number added, which the search below cannot follow: (first, last, step, who). Read by hand: the pin
# helpers of the stock application (0x020281dc..0x02028740) take the bank as an argument; the BootROM takes the USB controller's from a table at 0x106794.
INDEXED = [(base, base + 0x10, 4, 'stock') for base in (0x8000, 0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x8180, 0x81c0, 0x8200, 0x8380)]
PROGRAMS = ['rust-sdk/camera-app/build/camera-linked.elf', 'rust-sdk/devices/build/devices-linked.elf']
SOURCES = ['rust-sdk/jt5295/src', 'rust-sdk/apx/src', 'rust-sdk/romprobe', 'rust-sdk/launcher']

# ------------------------------------------------------------------ the code, as {address: word}, and where functions start

def words(data, base):
    return {base + i: struct.unpack_from('<I', data, i)[0] for i in range(0, len(data) & ~3, 4)}

def rom():
    code = words((ROOT / 'dumps/bootrom.bin').read_bytes(), 0x100000)
    return code, [0x104864, 0x104878, 0x100478, 0x10385c]

def hidden_rom():
    """The first KiB is known as text only: the accesses are read from it."""
    found = []
    text = (ROOT / 're/bootrom-hidden/listing.txt').read_text()
    for at, reg in re.findall(r'^([0-9a-f]{6}) +\w+ +l\.mtspr r0,r\d+,0x([0-9a-f]{4})', text, re.M):
        found.append((int(at, 16), 'W', int(reg, 16), None))
    for at, how, reg in re.findall(r'^([0-9a-f]{6}) +\w+ .*?\((read|write)s (?:register )?0x([0-9a-f]{4})', text, re.M):
        found.append((int(at, 16), how[0].upper(), int(reg, 16), None))
    return found

def flash(start, end, base):
    return words((ROOT / 'dumps/stock-flash.bin').read_bytes()[start:end], base)

def program(path):
    """The code sections only: data can read like an instruction."""
    if not (ROOT / path).exists():
        sys.exit(f'{path} is missing: cargo vpc build camera devices')
    data = (ROOT / path).read_bytes()
    table, count = struct.unpack_from('<I', data, 32)[0], struct.unpack_from('<H', data, 48)[0]
    code = {}
    for i in range(count):
        _, kind, flags, address, offset, size = struct.unpack_from('<6I', data, table + 40 * i)
        if kind == 1 and flags & 4:         # PROGBITS, executable
            code.update(words(data[offset:offset + size], address))
    return code

# ------------------------------------------------------------------ following the values

LOST = {3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 15, 17, 19, 21, 23, 25, 27, 29, 31}      # registers a call may change
MANY = 24
ANY = ('any',)

def signed(v, bits):
    return v - (1 << bits) if v >> (bits - 1) else v

def combine(a, b, f):
    """Values are sets of (number, whether a variable is added); None is anything."""
    if a is None and b is None:
        return None
    if a is None or b is None:
        known = a or b
        # number + variable: kept, for tables of registers
        return frozenset((n, True) for n, _ in known) if f == 'add' else None
    out = set()
    for x, i in a:
        for y, j in b:
            out.add(((x + y if f == 'add' else x | y) & 0xffffffff, i or j))
    return frozenset(out) if len(out) <= MANY else None

def analyse(code, starts=()):
    """[(address, 'R' or 'W', register or None, whether indexed, value written or None)]"""
    op = {a: w >> 26 for a, w in code.items()}
    def target(a, w):
        return a + 4 * signed(w & 0x3ffffff, 26)
    calls = {target(a, w) for a, w in code.items() if op[a] == 1}
    entries = {a for a in calls if a in code} | {a for a in starts if a in code}
    states, work = {}, []
    def reach(a, state):
        if a not in code:
            return
        old = states.get(a)
        if old is None:
            states[a] = dict(state)
            work.append(a)
            return
        changed = False
        for reg in list(old):
            new = state.get(reg)
            merged = old[reg] | new if new else None
            if merged is not None and len(merged) > MANY:
                merged = None
            if merged != old[reg]:
                changed = True
                if merged is None:
                    del old[reg]
                else:
                    old[reg] = merged
        if changed:
            work.append(a)
    def run():
        while work:
            a = work.pop()
            w, state = code[a], dict(states[a])
            o, d, s, t, k = op[a], w >> 21 & 31, w >> 16 & 31, w >> 11 & 31, w & 0xffff
            get = lambda r: frozenset({(0, False)}) if r == 0 else state.get(r)
            new = 'none'
            if o == 0x06 and not w & 0x10000:
                new = frozenset({(k << 16, False)})
            elif o == 0x2a:
                new = combine(get(s), frozenset({(k, False)}), 'or') if get(s) else None
            elif o == 0x27:
                new = combine(get(s), frozenset({(signed(k, 16) & 0xffffffff, False)}), 'add') if get(s) else None
            elif o == 0x38 and w & 0x3cf in (0, 4):
                new = combine(get(s), get(t), 'add' if w & 15 == 0 else 'or')
            elif o in (0x00, 0x01, 0x03, 0x04, 0x05, 0x09, 0x11, 0x12, 0x30, 0x39, 0x2f, 0x33, 0x35, 0x36, 0x37):
                pass
            elif o in (0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x1b, 0x28, 0x29, 0x2b, 0x2c, 0x2d, 0x2e, 0x38, 0x06):
                new = None
            else:
                continue                                    # no instruction of this CPU's code: data
            if new != 'none' and d:
                if new is None:
                    state.pop(d, None)
                else:
                    state[d] = new
            if o == 0x01 or o == 0x12:
                for r in LOST:
                    state.pop(r, None)
                reach(a + 4, state)
            elif o == 0x00:
                reach(target(a, w), state)
            elif o in (0x03, 0x04):
                reach(target(a, w), state)
                reach(a + 4, state)
            elif o not in (0x11, 0x09):
                reach(a + 4, state)
    for a in sorted(entries):
        reach(a, {})
    run()
    # functions that only tables point to, and interrupt handlers: what follows the end of code already followed
    while True:
        more = [a + 4 for a in states if op[a] in (0x00, 0x09, 0x11) and a + 4 in code and a + 4 not in states and code[a + 4]]
        if not more:
            break
        for a in more:
            if a not in states:
                reach(a, {})
        run()
    found = []
    for a, state in sorted(states.items()):
        w, o = code[a], op[a]
        if o not in (0x2d, 0x30):
            continue
        base = w >> 16 & 31
        number = w & 0xffff if o == 0x2d else w >> 21 << 11 & 0xf800 | w & 0x7ff
        values = frozenset({(0, False)}) if base == 0 else state.get(base)
        written = None
        if o == 0x30:
            v = frozenset({(0, False)}) if w >> 11 & 31 == 0 else state.get(w >> 11 & 31)
            written = sorted(n for n, i in v if not i) if v else None
        if not values:
            found.append((a, 'RW'[o == 0x30], None, False, written))
        for n, indexed in sorted(values or ()):
            found.append((a, 'RW'[o == 0x30], (n | number) & 0xffff, indexed, written))
    return found, len(states)

def everything():
    data = {}
    code, starts = rom()
    data['rom'], n1 = analyse(code, starts)
    data['rom'] += [(a, how, reg, False, v) for a, how, reg, v in hidden_rom()]
    data['boot'], n2 = analyse(flash(0x200, 0x2200, 0), [0x1cc, 0x2a4, 0x304])
    size = struct.unpack_from('<I', (ROOT / 'dumps/stock-flash.bin').read_bytes(), 0x28)[0] * 512
    data['stock'], n3 = analyse(flash(0x2200, 0x2200 + size, 0x02000000), [0x02000000])
    ours = []
    for path in PROGRAMS:
        ours += analyse(program(path), [0x02000000])[0]
    data['ours'] = ours
    return data, (n1, n2, n3)

def in_sources():
    """Register numbers written out in the drivers' sources: {number: files}."""
    found = defaultdict(set)
    for folder in SOURCES:
        for path in sorted((ROOT / folder).rglob('*')):
            if path.suffix not in ('.rs', '.S') or 'target' in path.parts:
                continue
            for line in path.read_text().splitlines():
                code = line.split('//')[0]
                if path.suffix == '.S' and not re.search(r'l\.m[tf]spr|l\.ori r\d+, *r0', code):
                    continue
                for number in re.findall(r'\b0x((?:48|8[0-9]|9[0-9]|a0|a8|b[0189]|c[0189]|d0|d8)[0-9a-f]{2})\b', code):
                    if int(number, 16) % 4 == 0:
                        found[int(number, 16)].add(str(path.relative_to(ROOT)))
    return found

NAMES = {'rom': 'BootROM', 'boot': 'bootstrap', 'stock': 'stock application', 'ours': 'our programs'}

def in_reference():
    """{number: whether its role is marked unknown}, from the tables' rows."""
    known = {}
    for line in REFERENCE.read_text().splitlines():
        cells = [c.strip() for c in line.split('|')]
        if len(cells) < 7 or not cells[1].startswith('`'):
            continue
        for first, last in re.findall(r'`([0-9a-f]{4})`(?:–`([0-9a-f]{4})`)?', cells[1]):
            a, b = int(first, 16), int(last or first, 16)
            for number in range(a, b + 1, 4):
                if number in known:
                    print('%04x is there twice' % number)
                known[number] = '?' in cells[5].split('·')[0]
    return known

def check(users, sources):
    known = in_reference()
    found = set(users) | set(sources)
    missing, more = sorted(found - set(known)), sorted(set(known) - found)
    print('%d registers found in the code, %d in %s' % (len(found), len(known), REFERENCE.relative_to(ROOT)))
    print('role marked unknown, in whole or in part: %d of those found' % sum(known.get(n, False) for n in found))
    if more:
        print('in the reference, but no access found (tried by hand on the camera): ' + ' '.join('%04x' % n for n in more))
    if missing:
        print('MISSING from the reference: ' + ' '.join('%04x' % n for n in missing))
    return 1 if missing else 0

def hexes(values):
    return '' if values is None else ' = ' + ' or '.join('%x' % v for v in values)

def main(arguments):
    data, _ = everything()
    users = defaultdict(lambda: defaultdict(set))
    for who, found in data.items():
        for _, how, register, indexed, _ in found:
            if register is not None and register not in NOT_REGISTERS:
                users[register][who].add(how)
    for first, last, step, who in INDEXED:
        for register in range(first, last + 1, step):
            users[register][who].update('RW')
    sources = {n: files for n, files in in_sources().items() if n not in NOT_REGISTERS}
    what = arguments[0] if arguments else 'check'
    if what == 'list':
        for register in sorted(set(users) | set(sources)):
            print('%04x  %s' % (register, '  '.join('%s %s' % (NAMES[w], ''.join(sorted(h))) for w, h in users[register].items()) or 'drivers\' sources only'))
    elif what == 'where':
        for wanted in arguments[1:]:
            for who, found in data.items():
                for at, how, register, indexed, value in found:
                    if register == int(wanted, 16):
                        print('%s  %-17s %7x  %s%s%s' % (wanted, NAMES[who], at, 'write' if how == 'W' else 'read', ', a variable added' if indexed else '', hexes(value)))
            for path in sorted(sources.get(int(wanted, 16), ())):
                print('%s  %s' % (wanted, path))
    elif what == 'unresolved':
        for who, found in data.items():
            for at, how, register, indexed, value in found:
                if who != 'ours' and (register is None or indexed):
                    print('%-17s %7x  %s  %s' % (NAMES[who], at, 'write' if how == 'W' else 'read', 'unknown' if register is None else '%04x + a variable' % register))
    else:
        return check(users, sources)
    return 0

if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
