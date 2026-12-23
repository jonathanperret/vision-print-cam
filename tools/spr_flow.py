"""What every l.mtspr of an image writes, read from its objdump listing, for the check_disasm.py of photo-print (and, for
the SDK's writes, of preview).

A forward data-flow pass over each function. A register holds, per bit, one of: 0, 1, "same as the bit just read from SPR s" (after
l.mfspr), or unknown. l.movhi/l.ori/l.andi/l.xori/l.addi/l.add/l.slli/l.srli/l.and/l.or/l.xor are followed, calls clobber the caller-saved registers,
anything else makes its destination unknown. At a l.mtspr the target register is known when its address register is a constant, and the
value says which bits are kept as read, set, cleared or unknown. The allowed write sites of tools/sdk_writes.txt are in these terms.
"""
import re
from pathlib import Path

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
        if r: state[r] = v; state[-r] = pc; state.pop(-(100 + r), None)   # state[-r]: where r was last defined, to recognise "the register just read" when its number is computed
    # printer1 addition: the compiler's one-bit update "((x ^ old) & c) ^ old" (the display driver's RS pin). state[-(100 + r)] = (S,) when r
    # holds "something xor the value read from SPR S", (S, c) after an l.andi with c; xor-ing that with the value read from S again gives
    # "S with the bits of c unknown, every other bit kept".
    def tag(r): return state.get(-(100 + r))
    pure = lambda v: v[1] == M and v[2] == 0 and v[3] == 0 and isinstance(v[0], int)
    if mnemonic == 'l.movhi': put(reg(ops[0]), const(number(ops[1]) << 16))
    elif mnemonic == 'l.ori': put(reg(ops[0]), combine(get(reg(ops[1])), const(number(ops[2]) & 0xffff), 'or'))
    elif mnemonic == 'l.andi':
        t = tag(reg(ops[1]))
        put(reg(ops[0]), combine(get(reg(ops[1])), const(number(ops[2]) & 0xffff), 'and'))
        if t and len(t) == 1 and reg(ops[0]): state[-(100 + reg(ops[0]))] = (t[0], number(ops[2]) & 0xffff)
    elif mnemonic == 'l.xori': put(reg(ops[0]), xor_const(get(reg(ops[1])), number(ops[2]) & M))
    elif mnemonic == 'l.addi':
        a, c = get(reg(ops[1])), number(ops[2]) & M
        # adding bits where the register is known to have zeros carries nothing: it is an "or" (GCC writes (v & ~mask) | code this way)
        put(reg(ops[0]), const(a[2] + c) if is_const(a) else combine(a, const(c), 'or') if not c & ~zeros(a) else UNKNOWN)
    elif mnemonic == 'l.add':                     # as l.addi: an "or" when no bit can be set on both sides
        a, b = get(reg(ops[1])), get(reg(ops[2]))
        put(reg(ops[0]), const(a[2] + b[2]) if is_const(a) and is_const(b) else combine(a, b, 'or') if zeros(a) | zeros(b) == M else UNKNOWN)
    elif mnemonic in ('l.slli', 'l.srli'):        # known bits move; bits kept from a register become unknown ones
        a, n = get(reg(ops[1])), number(ops[2])
        move = (lambda v: (v << n) & M) if mnemonic == 'l.slli' else (lambda v: v >> n)
        put(reg(ops[0]), (None, 0, move(a[2]), move(a[1] | a[3])))
    elif mnemonic in ('l.and', 'l.or'): put(reg(ops[0]), combine(get(reg(ops[1])), get(reg(ops[2])), mnemonic[2:]))
    elif mnemonic == 'l.xor':
        a, b = get(reg(ops[1])), get(reg(ops[2]))
        ta, tb = tag(reg(ops[1])), tag(reg(ops[2]))
        if is_const(b): put(reg(ops[0]), xor_const(a, b[2]))
        elif is_const(a): put(reg(ops[0]), xor_const(b, a[2]))
        elif ta and len(ta) == 2 and pure(b) and b[0] == ta[0]: put(reg(ops[0]), (b[0], M & ~ta[1], 0, ta[1]))
        elif tb and len(tb) == 2 and pure(a) and a[0] == tb[0]: put(reg(ops[0]), (a[0], M & ~tb[1], 0, tb[1]))
        else:
            put(reg(ops[0]), UNKNOWN)
            source = b if pure(b) else a if pure(a) else None
            if source and reg(ops[0]): state[-(100 + reg(ops[0]))] = (source[0],)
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
    else: state.clear()                           # data in a code section (some images have tables there), or an instruction not known here: forget everything

def analyse(instructions):
    """-> {pc: (target or None, value)} for every l.mtspr of one function"""
    index = {pc: i for i, (pc, _, _) in enumerate(instructions)}
    entry = {0: {}}                                   # instruction index -> state at its start ({} = everything unknown; missing = not reached)
    # printer3 fix: every jump target and every instruction after a conditional branch is a block start from the beginning, so that a
    # straight-line run stops there and merges. (In printer2's copy a run could pass a join point before a later jump made it a block start;
    # the join then kept only the jump's state: in printer3's motor_half_step a shared l.mtspr was reported "clears" where it may also set.)
    leaders = set()
    for i, (pc, mnemonic, operands) in enumerate(instructions):
        if mnemonic in ('l.bf', 'l.bnf', 'l.j'):
            try: target = index.get(number('0x' + operands.split()[0]))
            except (ValueError, IndexError): target = None
            if target is not None: leaders.add(target)
            if mnemonic != 'l.j': leaders.add(i + 1)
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
                if i in entry or i in leaders: flow(i, state); break
    run(None)
    # code reached only through a jump table or after a return: start from "everything unknown". printer3: an unreached l.nop right after
    # l.j/l.jr is the compiler's padding (-fno-delayed-branch); seeding it would merge "everything unknown" into the block it falls into,
    # so it is skipped and the instruction after it is treated as following the jump. (Every instruction is still swept for l.mtspr below.)
    after_jump = True
    for i in range(len(instructions)):
        if i not in entry and after_jump:
            if instructions[i][1] == 'l.nop': continue
            entry[i] = {}; work.append(i); run(None)
        after_jump = instructions[i][1] in ('l.j', 'l.jr')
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

def image(disasm, elf, where):   # -> {pc: (function, file, target or None, value)}; where: check_writes.where
    sites = {}
    for name, instructions in parse(disasm):
        for pc, site in analyse(instructions).items(): sites[pc] = (name,) + site
    files = where(elf, set(sites))
    return {pc: (name, files[pc][1], target, value) for pc, (name, target, value) in sites.items()}
