#!/usr/bin/env python3
"""Static check of the built image: every l.mtspr in build/preview.disasm, with the register it writes and what it does to each bit.
Host only.

    python3 check_disasm.py            report; exit status 1 if a rule is broken
    python3 check_disasm.py -v         also list every write site of sensor_stock.c

How: a forward data-flow pass over each function of the objdump listing. A register holds, per bit, one of: 0, 1, "same as the bit
just read from SPR s" (after l.mfspr), or unknown. l.movhi/l.ori/l.andi/l.xori/l.addi/l.and/l.or/l.xor are followed, calls clobber the
caller-saved registers, anything else makes its destination unknown. At a l.mtspr the target register is known when its address
register is a constant, and the value says which bits are kept as read, set, cleared or unknown.

Rules checked on the preview image:
  1. code from sensor_stock.c: every write has a known target; pin registers only in bank D (0x8xxc); in those, bit 0 (PD0) is always
     "same as read"; no register outside the sensor-side list of check_writes.py; no bits outside that list's masks.
  1b. code from capture_stock.c: every write has a known target in the capture list of check_writes.py (0xb000..0xb068, 0xb180..0xb1e8,
     0x8840, 0x4800); no pin register; in 0x8840 only bit 27 and in 0x4800 only bit 14 are not "same as read".
  2. code from main.c and stubs.c: no l.mtspr at all.
  3. all other code (the SDK, libc): every write to a pin register of bank A, B, D or E, and every write whose target is not a
     constant, either is in a function that has the same write (same function name, target and bit effect) in the DOOM image for
     this board, or writes back exactly the value it has just read from that register.
"""
import re, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from check_writes import SENSOR, CAPTURE, TOOLCHAIN, SENSOR_ELF, DOOM_ELF, is_pin_register, where

M = 0xffffffff
UNKNOWN = (None, 0, 0, M)                      # (spr, keep mask, ones mask, unknown mask); the remaining bits are zero
def const(c): return (None, 0, c & M, 0)
def is_const(v): return v[1] == 0 and v[3] == 0
def zeros(v): return M & ~(v[1] | v[2] | v[3])

def combine(a, b, op):
    """bitwise and/or of two abstract values"""
    az, bz = zeros(a), zeros(b)
    same = a[1] & b[1] if a[0] == b[0] else 0
    if op == 'and':
        zero = az | bz
        ones = a[2] & b[2]
        keep = (same | (a[1] & b[2]) | (b[1] & a[2])) & ~zero
    else:
        ones = a[2] | b[2]
        zero = az & bz
        keep = (same | (a[1] & bz) | (b[1] & az)) & ~ones
    spr = a[0] if a[1] & keep else b[0] if b[1] & keep else None
    if a[0] is not None and b[0] is not None and a[0] != b[0] and (a[1] & keep) and (b[1] & keep):   # keeps from two different registers
        keep_a = a[1] & keep; keep = keep_a; spr = a[0]
    return (spr if keep else None, keep, ones, M & ~(keep | ones | zero))

def xor_const(a, c):
    if is_const(a): return const(a[2] ^ c)
    ones = (a[2] & ~c) | (zeros(a) & c)
    keep = a[1] & ~c
    unknown = a[3] | (a[1] & c)
    return (a[0] if keep else None, keep, ones, unknown)

def meet(a, b):
    if a == b: return a
    keep = a[1] & b[1] if a[0] == b[0] else 0
    ones = a[2] & b[2]
    zero = zeros(a) & zeros(b)
    return (a[0] if keep else None, keep, ones, M & ~(keep | ones | zero))

CALLEE_SAVED = {1, 2, 10} | set(range(14, 32, 2))
LINE = re.compile(r'^\s*([0-9a-f]+):\t(?:[0-9a-f]{2} ){4}\t(\S+)\s*(.*)$')
HEAD = re.compile(r'^([0-9a-f]{8}) <(.+)>:$')

def parse(path):
    functions, current = [], None
    for line in Path(path).read_text().split('\n'):
        m = HEAD.match(line)
        if m: current = (m.group(2), []); functions.append(current); continue
        m = LINE.match(line)
        if m and current: current[1].append((int(m.group(1), 16), m.group(2), m.group(3).split(' <')[0]))
    return functions

def reg(text): return int(text[1:])
def number(text): return int(text, 16) if text.startswith(('0x', '-0x')) else int(text)

def step(state, mnemonic, operands, sites, pc):
    ops = [o.strip() for o in operands.split(',')] if operands else []
    try: return _step(state, mnemonic, ops, sites, pc)
    except (ValueError, IndexError): state.clear()   # operands that do not parse: data decoded as code

def _step(state, mnemonic, ops, sites, pc):
    def get(r): return const(0) if r == 0 else state.get(r, UNKNOWN)
    def put(r, v):
        if r: state[r] = v; state[-r] = pc            # state[-r]: where r was last defined, to recognise "the register just read" when its number is computed
    if mnemonic == 'l.movhi': put(reg(ops[0]), const(number(ops[1]) << 16))
    elif mnemonic == 'l.ori': put(reg(ops[0]), combine(get(reg(ops[1])), const(number(ops[2]) & 0xffff), 'or'))
    elif mnemonic == 'l.andi': put(reg(ops[0]), combine(get(reg(ops[1])), const(number(ops[2]) & 0xffff), 'and'))
    elif mnemonic == 'l.xori': put(reg(ops[0]), xor_const(get(reg(ops[1])), number(ops[2]) & M))
    elif mnemonic == 'l.addi':
        a = get(reg(ops[1]))
        put(reg(ops[0]), const(a[2] + number(ops[2])) if is_const(a) else UNKNOWN)
    elif mnemonic in ('l.and', 'l.or'): put(reg(ops[0]), combine(get(reg(ops[1])), get(reg(ops[2])), mnemonic[2:]))
    elif mnemonic == 'l.xor':
        a, b = get(reg(ops[1])), get(reg(ops[2]))
        put(reg(ops[0]), xor_const(a, b[2]) if is_const(b) else xor_const(b, a[2]) if is_const(a) else UNKNOWN)
    elif mnemonic == 'l.mfspr':
        a = get(reg(ops[1]))
        put(reg(ops[0]), ((a[2] | number(ops[2])), M, 0, 0) if is_const(a) else (('computed', reg(ops[1]), state.get(-reg(ops[1])), number(ops[2])), M, 0, 0))
    elif mnemonic == 'l.mtspr':
        a = get(reg(ops[0]))
        value = get(reg(ops[1]))
        if is_const(a): target = a[2] | number(ops[2])
        else:
            target = None
            if value[0] == ('computed', reg(ops[0]), state.get(-reg(ops[0])), number(ops[2])): value = ('same', value[1], value[2], value[3])
            elif isinstance(value[0], tuple): value = (None, 0, value[2], M & ~value[2] & ~zeros(value))
        if sites is not None: sites[pc] = (target, value)
    elif mnemonic in ('l.jal', 'l.jalr'):
        for r in list(state):
            if abs(r) not in CALLEE_SAVED: del state[r]
    elif mnemonic in ('l.sw', 'l.sb', 'l.sh', 'l.bf', 'l.bnf', 'l.j', 'l.jr', 'l.nop', 'l.rfe', 'l.sys', 'l.trap', 'l.msync', 'l.psync', 'l.csync') or mnemonic.startswith('l.sf'):
        pass
    elif ops and re.fullmatch(r'r\d+', ops[0]): put(reg(ops[0]), UNKNOWN)
    else: state.clear()                           # data in a code section (the DOOM image has tables there), or an instruction not known here: forget everything

def analyse(instructions):
    """-> {pc: (target or None, value)} for every l.mtspr of one function"""
    index = {pc: i for i, (pc, _, _) in enumerate(instructions)}
    entry = {0: {}}                                   # instruction index -> state at its start ({} = everything unknown; missing = not reached)
    work = [0]
    def flow(i, state):
        if i is None or i >= len(instructions): return
        if i not in entry: entry[i] = dict(state); work.append(i); return
        merged = {r: (meet(v, state[r]) if r > 0 else v if v == state[r] else ('merge', i)) for r, v in entry[i].items() if r in state}
        merged = {r: v for r, v in merged.items() if v != UNKNOWN}
        if merged != entry[i]: entry[i] = merged; work.append(i)
    def run(collect):
        while work:
            i = work.pop()
            state = dict(entry[i])
            while i < len(instructions):
                pc, mnemonic, operands = instructions[i]
                step(state, mnemonic, operands, collect, pc)
                if mnemonic in ('l.bf', 'l.bnf'): flow(index.get(number('0x' + operands.split()[0])), state); flow(i + 1, state); break
                if mnemonic == 'l.j': flow(index.get(number('0x' + operands.split()[0])), state); break
                if mnemonic == 'l.jr': break
                i += 1
                if i in entry: flow(i, state); break
    run(None)
    for i in range(len(instructions)):                # code reached only through a jump table or after a return: start from "everything unknown"
        if i not in entry and (i == 0 or instructions[i - 1][1] in ('l.j', 'l.jr')): entry[i] = {}; work.append(i); run(None)
    # final pass: one linear sweep per block start with the converged entry states
    sites = {}
    starts = sorted(entry)
    for n, i in enumerate(starts):
        state = dict(entry[i]); end = starts[n + 1] if n + 1 < len(starts) else len(instructions)
        for j in range(i, end):
            pc, mnemonic, operands = instructions[j]
            step(state, mnemonic, operands, sites, pc)
    return sites

def describe(value):
    spr, keep, ones, unknown = value
    if is_const(value): return 'constant %08x' % ones
    parts = []
    if keep: parts.append('keeps %08x of %s' % (keep, 'the register it writes' if spr == 'same' else '%04x' % spr if isinstance(spr, int) else 'another register'))
    if ones: parts.append('sets %08x' % ones)
    if zeros(value): parts.append('clears %08x' % zeros(value))
    if unknown: parts.append('unknown %08x' % unknown)
    return ', '.join(parts)

def image(disasm, elf):
    sites = {}
    for name, instructions in parse(disasm):
        for pc, site in analyse(instructions).items(): sites[pc] = (name,) + site
    files = where(elf, set(sites))
    return {pc: (name, files[pc][1], target, value) for pc, (name, target, value) in sites.items()}

def main():
    verbose = '-v' in sys.argv
    mine = image(HERE / 'build' / 'preview.disasm', SENSOR_ELF)
    doom = image(DOOM_ELF.with_suffix('.disasm'), DOOM_ELF)
    strip = lambda name: re.sub(r'\.(part|constprop|isra|lto_priv|cold)\.\d+', '', name)      # GCC's clones of one source function
    comparable = lambda value: (value[0] if isinstance(value[0], (int, str)) or value[0] is None else 'other',) + value[1:]
    doom_set = {(strip(name), target, comparable(value)) for name, file, target, value in doom.values()}
    def no_op(target, value): return value[1] == M and (value[0] == 'same' or (target is not None and value[0] == target))
    problems = []
    print(f'preview: {len(mine)} l.mtspr instructions; DOOM image: {len(doom)}')

    print('\n1. sensor_stock.c')
    per_target = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file != 'sensor_stock.c': continue
        per_target[target].append((pc, name, value))
        if target is None: problems.append(f'{pc:x} {name}: target not a constant'); continue
        if target not in SENSOR: problems.append(f'{pc:x} {name}: writes {target:04x}, not a sensor-side register')
        elif target not in (0x9090, 0x909c, 0x90a0):
            allowed = SENSOR[target][0]
            if not (value[0] == target and (value[1] | allowed) == M):
                problems.append(f'{pc:x} {name}: {target:04x} bits outside {allowed:08x} are not kept as read ({describe(value)})')
        if is_pin_register(target):
            if (target >> 2) & 15 != 3: problems.append(f'{pc:x} {name}: pin register {target:04x} is not bank D')
            if not (value[0] == target and value[1] & 1): problems.append(f'{pc:x} {name}: {target:04x} bit 0 (PD0) is not kept as read')
    for target in sorted(per_target, key=lambda t: -1 if t is None else t):
        entries = per_target[target]
        touched = 0
        for pc, name, value in entries: touched |= M & ~value[1] if value[0] == target else M
        print('  %s: %2d write sites, bits not simply kept: %08x   %s' % ('????' if target is None else '%04x' % target, len(entries), touched,
              SENSOR.get(target, ('NOT IN THE LIST',))[-1]))
        if verbose:
            for pc, name, value in entries: print('      %08x %-22s %s' % (pc, name, describe(value)))

    print('\n1b. capture_stock.c')
    per_target = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file != 'capture_stock.c': continue
        per_target[target].append((pc, name, value))
        if target is None: problems.append(f'{pc:x} {name}: target not a constant'); continue
        if target not in CAPTURE: problems.append(f'{pc:x} {name}: writes {target:04x}, not a capture-side register'); continue
        if is_pin_register(target): problems.append(f'{pc:x} {name}: pin register {target:04x}')
        allowed = CAPTURE[target][0]
        if allowed != M and not (value[0] == target and (value[1] | allowed) == M):
            problems.append(f'{pc:x} {name}: {target:04x} bits outside {allowed:08x} are not kept as read ({describe(value)})')
    for target in sorted(per_target, key=lambda t: -1 if t is None else t):
        entries = per_target[target]
        print('  %s: %2d write sites   %s' % ('????' if target is None else '%04x' % target, len(entries), CAPTURE.get(target, ('', 'NOT IN THE LIST'))[1]))
        if verbose:
            for pc, name, value in entries: print('      %08x %-22s %s' % (pc, name, describe(value)))

    print('\n2. main.c, stubs.c')
    count = 0
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file in ('main.c', 'stubs.c'): count += 1; problems.append(f'{pc:x} {name} ({file}): l.mtspr')
    print(f'  {count} l.mtspr instructions')

    print('\n3. other code: writes to pin registers of banks A, B, D, E, and writes with a computed target')
    seen = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file in ('sensor_stock.c', 'capture_stock.c', 'main.c', 'stubs.c'): continue
        if target is not None and not (is_pin_register(target) and (target >> 2) & 15 in (0, 1, 3, 4)): continue
        in_doom = 'same in DOOM' if (strip(name), target, comparable(value)) in doom_set else 'writes back what it read' if no_op(target, value) else ''
        seen[(name, file, target, in_doom)].append((pc, value))
        if not in_doom: problems.append(f'{pc:x} {name} ({file}): write to {"computed target" if target is None else "%04x" % target} ({describe(value)}) has no equal in the DOOM image')
    for (name, file, target, in_doom), entries in sorted(seen.items(), key=lambda kv: (kv[0][1], kv[0][0], kv[0][2] or 0)):
        effects = sorted({describe(value) for pc, value in entries})
        print('  %-28s %-18s %-9s %d site(s)  %s  [%s]' % (name, file, 'computed' if target is None else '%04x' % target, len(entries),
              in_doom or 'NOT IN DOOM', '; '.join(effects)))

    doom_other = {(name, target) for name, file, target, value in doom.values() if target is None or (is_pin_register(target) and (target >> 2) & 15 in (0, 1, 3, 4))}
    mine_other = {(name, target) for name, file, target, value in mine.values() if file not in ('sensor_stock.c', 'capture_stock.c')}
    only_doom = sorted({name for name, target in doom_other - mine_other})
    print('\n  functions with such writes that only the DOOM image has: ' + (', '.join(only_doom) or 'none'))

    print('\nproblems: ' + ('none' if not problems else ''))
    for p in problems: print('  ' + p)
    return 1 if problems else 0

if __name__ == '__main__':
    sys.exit(main())
