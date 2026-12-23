#!/usr/bin/env python3
"""Static check of the built image: every l.mtspr in build/photo-print.disasm, with the register it writes and what it does to each bit.
Host only.

    python3 check_disasm.py            report; exit status 1 if a rule is broken
    python3 check_disasm.py -v         also list every write site of printer_stock.c

How (the analysis is sensorid/check_disasm.py's, copied): a forward data-flow pass over each function of the objdump listing. A register
holds, per bit, one of: 0, 1, "same as the bit just read from SPR s" (after l.mfspr), or unknown. l.movhi/l.ori/l.andi/l.xori/l.addi/
l.and/l.or/l.xor are followed, calls clobber the caller-saved registers, anything else makes its destination unknown. At a l.mtspr the
target register is known when its address register is a constant, and the value says which bits are kept as read, set, cleared or unknown.

Rules checked on photo-print (printer4's, with preview's rules for the sensor and capture files added as 1s and 1c):
  0. PA9 is SET in exactly one place in the whole image: strobe_pulse's write of 0x8000; that function compares its argument with the
     cap (120 = 0x78) and reads PB6 (0x8004 bit 6) before that write, and clears bit 9 again after it (a pattern check on its listing).
     PB5 is changed only by head_latch, PD13/PD15 (0x800c and bank D configuration registers) only by head_shift_pass, head_pins_setup and
     head_pins_restore, 0x8348 (bits 0..2 only) and 0x9094 (bit 7 only) only by i2c_off and the two restores.
  1. code from printer_stock.c: every write has a constant target, one of the registers of check_writes.py's PRINTER list. For the bank A
     pin registers the value must be the register just read with at most: PA9's bit cleared (never set, never unknown) except in 0x8380
     where it may only be set; PA6's and PA7's bits set, cleared or taken from the entry snapshot as the rule table says, but in 0x8000
     kept as read, but PA3's bit, which may be set or cleared. Every other bit of bank A is kept as read. In bank B only 0x8004, every
     bit kept as read but PB6's; exactly one write site in the whole image sets PB6 (pb6_high in pst_job). In bank D only 0x800c bit 0
     (PD0), in bank E only 0x8010 bits 10 and 11 (PE10, PE11), set or cleared, one bit per write.
  1b. motor phases (printer3): the writes that change a phase bit are exactly the expected set: motor_half_step has 2 sites per phase
     (set, clear), motor_all_off 1 per phase (clear), in the stock order PD0, PE10, PA3, PE11; no other function of the image has a
     constant-target write to a pin register of bank A, D or E that does not keep the phase bits as read.
  1s. code from sensor_stock.c (preview's rule 1): every write has a known target; pin registers only in bank D; in those, bit 0 (PD0)
     is always "same as read"; no register outside SENSOR of check_writes.py; no bits outside that list's masks.
  1c. code from capture_stock.c (preview's rule 1b): every write has a known target in CAPTURE; no pin register; in 0x8840 only bit 27
     and in 0x4800 only bit 14 are not "same as read".
  2. code from main.c, photo.c, stubs.c and stock_loops.S: no l.mtspr at all. The two stock loops are byte-identical to re/stock-211646-app.bin at
     0x020499c0 and 0x020272d8 and sit at the same address modulo 64.
  3. PA9 in the whole image: every write with the constant target 0x8000 (level), 0x8080 (pull-up) or 0x81c0 (force-high) keeps bit 9
     as read from that register or clears it. Every write to a pin register of bank B, D or E with a constant target keeps the bits of
     PB0 PB1 PB5 PB6, PD0 PD13 PD15, PE10 PE11 PE15 as read, and every bank A one keeps PA3 (PD13/PD15: but in sensor_stock.c, the
     sensor's bus).
  4. all other code (the SDK, libc): every write to a pin register of bank A, B, D or E, and every write whose target is not a
     constant, either is in a function that has the same write (same function name, target and bit effect) in the DOOM image for
     this board, or writes back exactly the value it has just read from that register. The writes with a computed target are listed:
     the data-flow pass cannot name their register, so for those the proof is "the same code as the DOOM image" plus the emulator trace.
"""
import re, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from check_writes import PRINTER, FORBIDDEN, TOOLCHAIN, IMAGE_ELF, DOOM_ELF, EXPERIMENT_FILE, SILENT_FILES, PA9, PA7, PA6, PB6, is_pin_register, bank, where
from check_writes import SENSOR, CAPTURE, SENSOR_FILE, CAPTURE_FILE
from check_writes import PA3, PD0, PE10, PE11, MOTOR_BITS, MOTOR_FUNCTIONS, PB5, PD13, PD15, HEAD_FUNCTIONS, HEAD_PINS, I2C_REGS, SETUP_FUNCTION, SETUP_PINS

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
    else: state.clear()                           # data in a code section (the DOOM image has tables there), or an instruction not known here: forget everything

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

def image(disasm, elf):   # -> {pc: (function, file, target or None, value)}
    sites = {}
    for name, instructions in parse(disasm):
        for pc, site in analyse(instructions).items(): sites[pc] = (name,) + site
    files = where(elf, set(sites))
    return {pc: (name, files[pc][1], target, value) for pc, (name, target, value) in sites.items()}

STOCK_LOOPS = (('pst_stock_delay20', 0x020499c0, 16), ('pst_stock_delay_ms', 0x020272d8, 15), ('pst_stock_delay500', 0x02049984, 15))
def stock_loops(disasm, problems):
    """bytes of the two copied loops against the stock application image"""
    stock = (HERE.parent.parent / 're' / 'stock-211646-app.bin').read_bytes()
    text = Path(disasm).read_text().split('\n')
    for name, address, count in STOCK_LOOPS:
        start = next(i for i, line in enumerate(text) if line.endswith('<%s>:' % name))
        mine_address = int(text[start].split()[0], 16)
        mine = b''.join(bytes.fromhex(''.join(line.split('\t')[1].split())) for line in text[start + 1:start + 1 + count])
        theirs = stock[address - 0x02000000:address - 0x02000000 + 4 * count]
        same, aligned = mine == theirs, mine_address % 64 == address % 64
        print('  %-18s at %08x: %d instructions %s stock 0x%08x..0x%08x; address modulo 64: %d, stock %d' % (name, mine_address, count,
              'IDENTICAL to' if same else 'DIFFER from', address, address + 4 * count - 4, mine_address % 64, address % 64))
        if not same: problems.append(f'{name}: bytes differ from the stock loop')
        if not aligned: problems.append(f'{name}: not at the stock address modulo 64')
        if text[start + count].split('\t')[2].split()[0] != 'l.jr': problems.append(f'{name}: does not end with l.jr')

def main():
    verbose = '-v' in sys.argv
    disasm = IMAGE_ELF.with_suffix('.disasm')      # build/photo-print.disasm (another image's when IMAGE_ELF is set by a caller)
    mine = image(disasm, IMAGE_ELF)
    doom = image(DOOM_ELF.with_suffix('.disasm'), DOOM_ELF)
    strip = lambda name: re.sub(r'\.(part|constprop|isra|lto_priv|cold)\.\d+', '', name)      # GCC's clones of one source function
    comparable = lambda value: (value[0] if isinstance(value[0], (int, str)) or value[0] is None else 'other',) + value[1:]
    doom_set = {(strip(name), target, comparable(value)) for name, file, target, value in doom.values()}
    def no_op(target, value): return value[1] == M and (value[0] == 'same' or (target is not None and value[0] == target))
    problems = []
    print(f'photo-print: {len(mine)} l.mtspr instructions; DOOM image: {len(doom)}')

    print('\n1. ' + EXPERIMENT_FILE)
    # bank A pin registers: (bits that may be set, bits that may be cleared, bits that may come from elsewhere = the entry snapshot)
    # the phase bits may also be "unknown" (= set or cleared by the pattern: the compiler joins phase_set and phase_clear on one l.mtspr),
    # but only in motor_half_step (checked below)
    HD = PD13 | PD15
    RULE = {0x8000: (PA3 | PA9, PA9 | PA3, PA3), 0x8004: (PB6 | PB5, PB6 | PB5, 0), 0x800c: (PD0 | HD, PD0 | HD, PD0 | HD),
            0x8010: (PE10 | PE11, PE10 | PE11, PE10 | PE11),
            0x8380: (PA9 | PA6 | PA7, 0, PA6 | PA7),
            0x8040: (PA6 | PA7, PA9, PA6 | PA7), 0x8080: (PA6, PA9 | PA7, PA6 | PA7),
            0x838c: (HD, 0, HD)}
    for r in (0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200): RULE[r] = (0, PA9 | PA6 | PA7, PA6 | PA7)
    for r in (0x804c, 0x808c, 0x80cc, 0x810c, 0x814c, 0x81cc, 0x820c): RULE[r] = (0, HD, HD)
    # pst_cold_setup, and nothing else, makes the motor, supply and latch pins outputs
    COLD = {base + 4 * b: ((bits, 0, 0) if base == 0x8380 else (0, bits, 0)) for b, bits in SETUP_PINS.items()
            for base in (0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200, 0x8380)}
    COLD[0x8004] = (PB5, 0, 0)
    head_ok = lambda name: strip(name) in HEAD_FUNCTIONS
    per_target = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file != EXPERIMENT_FILE: continue
        per_target[target].append((pc, name, value))
        if target is None: problems.append(f'{pc:x} {name}: target not a constant'); continue
        if target not in PRINTER: problems.append(f'{pc:x} {name}: writes {target:04x}, not a register of the experiment'); continue
        if is_pin_register(target):
            may_set, may_clear, may_unknown = (COLD if strip(name) == SETUP_FUNCTION else RULE).get(target, (0, 0, 0))
            spr, keep, ones, unknown = value
            if spr != target: problems.append(f'{pc:x} {name}: {target:04x} is not written with the value read from it ({describe(value)})'); continue
            if ones & ~may_set: problems.append(f'{pc:x} {name}: {target:04x} sets {ones & ~may_set:08x}')
            if zeros(value) & ~may_clear: problems.append(f'{pc:x} {name}: {target:04x} clears {zeros(value) & ~may_clear:08x}')
            if unknown & ~may_unknown: problems.append(f'{pc:x} {name}: {target:04x} bits {unknown & ~may_unknown:08x} unknown')
            if unknown & MOTOR_BITS.get(target, 0) and strip(name) != 'motor_half_step': problems.append(f'{pc:x} {name}: {target:04x} phase bit set or cleared outside motor_half_step')
            if target == 0x8000 and ones & PA9 and strip(name) != 'strobe_pulse': problems.append(f'{pc:x} {name}: sets PA9 outside strobe_pulse')
            if bank(target) in HEAD_PINS and (M & ~keep) & HEAD_PINS[bank(target)] and not head_ok(name):
                problems.append(f'{pc:x} {name}: {target:04x} changes a head pin (PB5/PD13/PD15) outside the head functions')
            if bin(M & ~keep).count('1') != 1: problems.append(f'{pc:x} {name}: {target:04x} touches more than one bit ({describe(value)})')
        elif target in I2C_REGS:
            mask, functions = I2C_REGS[target]
            if value[0] != target or (M & ~value[1]) & ~mask: problems.append(f'{pc:x} {name}: {target:04x} written with more than bits {mask:x} changed ({describe(value)})')
            if strip(name) not in functions: problems.append(f'{pc:x} {name}: {target:04x} written outside {functions}')
    for target in sorted(per_target, key=lambda t: -1 if t is None else t):
        entries = per_target[target]
        touched = 0
        for pc, name, value in entries: touched |= M & ~value[1] if value[0] == target else M
        print('  %s: %2d write sites, bits not simply kept: %08x   %s' % ('????' if target is None else '%04x' % target, len(entries), touched,
              PRINTER.get(target, ('', '', 'NOT IN THE LIST'))[-1]))
        if verbose:
            for pc, name, value in entries: print('      %08x %-30s %s' % (pc, name, describe(value)))

    sets = [(pc, name) for pc, (name, file, target, value) in sorted(mine.items()) if target == 0x8004 and value[2] & PB6]
    unknown_pb6 = [(pc, name, file) for pc, (name, file, target, value) in sorted(mine.items())
                   if (target is None or (is_pin_register(target) and bank(target) == 1)) and file != EXPERIMENT_FILE and value[0] != 'same'
                   and not (target is not None and value[0] == target and value[1] & PB6)]
    print('  write sites that set PB6 (0x8004 bit 6), whole image: ' + ', '.join('%08x %s' % s for s in sets))
    if len(sets) != 1 or sets[0][1] != 'pst_job': problems.append(f'PB6 set sites: {sets} (expected exactly one, in pst_job)')

    print('\n0. PA9 set sites, whole image (any l.mtspr whose target is 0x8000 and whose value may have bit 9 set without having read it so)')
    pa9_sets = [(pc, name, file) for pc, (name, file, target, value) in sorted(mine.items())
                if (target == 0x8000 or target is None) and not (value[0] in (0x8000, 'same') and value[1] & PA9) and not (zeros(value) & PA9)]
    for pc, name, file in pa9_sets: print('  %08x %s (%s)%s' % (pc, name, file, '   computed target: SDK code, covered by rule 4 (same write in the DOOM image)' if mine[pc][2] is None else ''))
    if [(strip(n), f) for pc, n, f in pa9_sets if not (f != EXPERIMENT_FILE and mine[pc][2] is None)] != [('strobe_pulse', EXPERIMENT_FILE)]:
        problems.append(f'PA9 set sites: {pa9_sets} (expected exactly one, in strobe_pulse)')
    text = Path(disasm).read_text().split('\n')
    start = next(i for i, line in enumerate(text) if line.endswith('<strobe_pulse>:'))
    body = []
    for line in text[start + 1:]:
        if not line.strip(): break
        m = LINE.match(line)
        if m: body.append((int(m.group(1), 16), m.group(2), m.group(3).split(' <')[0]))
    set_pc = next((pc for pc, n, f in pa9_sets if strip(n) == 'strobe_pulse'), None)
    before = [(m, o) for pc, m, o in body if set_pc is not None and pc < set_pc]
    after = [(m, o) for pc, m, o in body if set_pc is not None and pc > set_pc]
    cap = any(m == 'l.ori' and o.replace(' ', '').endswith(',r0,0x78') for m, o in before) and any(m in ('l.sfgtu', 'l.sfleu', 'l.sfgtui', 'l.sfleui') for m, o in before)
    pb6 = any(m == 'l.ori' and o.replace(' ', '').endswith(',r0,0x8004') for m, o in before) and any(m == 'l.andi' and o.replace(' ', '').endswith(',0x40') for m, o in before)
    delay = any(m == 'l.jal' and 'pst_stock_delay20' in line for line in text[start:start + len(body) + 1] for m in ['l.jal'] if 'l.jal' in line)
    clear = any(m == 'l.xori' and o.replace(' ', '').endswith(',r0,-513') for m, o in after)
    print('  strobe_pulse: cap compare with 0x78 before the set: %s; PB6 read (0x8004 & 0x40) before the set: %s; calls pst_stock_delay20: %s; '
          'bit 9 cleared (xori -513) after the set: %s' % (cap, pb6, delay, clear))
    if not (cap and pb6 and delay and clear): problems.append('strobe_pulse: cap, PB6 check, delay or clear not found around the PA9 set')

    print('\n1b. motor phases: every constant-target write that does not keep a phase bit as read, whole image')
    PHASES = ((0x800c, PD0, 'PD0'), (0x8010, PE10, 'PE10'), (0x8000, PA3, 'PA3'), (0x8010, PE11, 'PE11'))
    # motor_half_step: one site per phase, "set or clear" (the compiler's join of the two macros), or two (set, clear) if it does not join
    EXPECTED_JOINED = [('motor_half_step', l, 'set or clear') for l in ('PD0', 'PE10', 'PA3', 'PE11')]
    EXPECTED_SPLIT = [('motor_half_step', l, e) for l in ('PD0', 'PE10', 'PA3', 'PE11') for e in ('set', 'clear')]
    EXPECTED = [
                ('motor_all_off', 'PD0', 'clear'), ('motor_all_off', 'PE10', 'clear'), ('motor_all_off', 'PA3', 'clear'), ('motor_all_off', 'PE11', 'clear')]
    phase_sites = []
    for pc, (name, file, target, value) in sorted(mine.items()):
        for reg, bit, label in PHASES:
            if target != reg and not (target is None and file == EXPERIMENT_FILE): continue
            spr, keep, ones, unknown = value
            kept = target is not None and spr == target and keep & bit
            if kept: continue
            effect = 'set' if ones & bit else 'clear' if zeros(value) & bit else 'set or clear'
            phase_sites.append((pc, strip(name), file, label, effect))
            print('  %08x %-22s %-16s %-5s %s' % (pc, name, file, label, effect))
    got = sorted((n, l, e) for pc, n, f, l, e in phase_sites)
    if (got != sorted(EXPECTED + EXPECTED_JOINED) and got != sorted(EXPECTED + EXPECTED_SPLIT)) or any(f != EXPERIMENT_FILE for pc, n, f, l, e in phase_sites):
        problems.append('motor phase write sites differ from the expected set: %s' % got)
    for function in MOTOR_FUNCTIONS:     # stock order within each function: PD0, PE10, PA3, PE11
        order = [l for pc, n, f, l, e in sorted(phase_sites) if n == function]
        compact = [l for i, l in enumerate(order) if not i or order[i - 1] != l]
        print('  %s: order of phase writes in the code: %s' % (function, ' '.join(compact)))
        if compact != ['PD0', 'PE10', 'PA3', 'PE11']: problems.append(f'{function}: phase writes not in the stock order PD0 PE10 PA3 PE11')
    print('  expected set: motor_half_step one site per phase that sets or clears it (or one set and one clear), motor_all_off one clear per phase: ' +
          ('MATCHES' if not any(p.startswith('motor phase write sites') for p in problems) else 'DIFFERS'))

    print('\n1s. ' + SENSOR_FILE)
    per_target = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file != SENSOR_FILE: continue
        per_target[target].append((pc, name, value))
        if target is None: problems.append(f'{pc:x} {name}: target not a constant'); continue
        if target not in SENSOR: problems.append(f'{pc:x} {name}: writes {target:04x}, not a sensor-side register')
        elif target not in (0x9090, 0x909c, 0x90a0):
            allowed = SENSOR[target][0]
            if not (value[0] == target and (value[1] | allowed) == M):
                problems.append(f'{pc:x} {name}: {target:04x} bits outside {allowed:08x} are not kept as read ({describe(value)})')
        if is_pin_register(target):
            if bank(target) != 3: problems.append(f'{pc:x} {name}: pin register {target:04x} is not bank D')
            if not (value[0] == target and value[1] & 1): problems.append(f'{pc:x} {name}: {target:04x} bit 0 (PD0) is not kept as read')
    for target in sorted(per_target, key=lambda t: -1 if t is None else t):
        entries = per_target[target]
        touched = 0
        for pc, name, value in entries: touched |= M & ~value[1] if value[0] == target else M
        print('  %s: %2d write sites, bits not simply kept: %08x   %s' % ('????' if target is None else '%04x' % target, len(entries), touched,
              SENSOR.get(target, ('NOT IN THE LIST',))[-1]))
        if verbose:
            for pc, name, value in entries: print('      %08x %-22s %s' % (pc, name, describe(value)))

    print('\n1c. ' + CAPTURE_FILE)
    per_target = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file != CAPTURE_FILE: continue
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

    print('\n2. main.c, photo.c, stubs.c, stock_loops.S')
    count = 0
    loop_names = {name for name, address, n in STOCK_LOOPS}
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file in SILENT_FILES or name in loop_names: count += 1; problems.append(f'{pc:x} {name} ({file}): l.mtspr')
    print(f'  {count} l.mtspr instructions')
    stock_loops(disasm, problems)

    print('\n3. whole image, writes with a constant target')
    level_sites = 0
    for pc, (name, file, target, value) in sorted(mine.items()):
        if target is None or not is_pin_register(target): continue
        spr, keep, ones, unknown = value
        kept = keep if spr == target else 0
        if target in (0x8000, 0x8080, 0x81c0):
            level_sites += 1
            if not ((kept | zeros(value)) & PA9) and not (target == 0x8000 and file == EXPERIMENT_FILE and strip(name) == 'strobe_pulse'):
                problems.append(f'{pc:x} {name} ({file}): {target:04x} bit 9 (PA9) may be written 1 ({describe(value)})')
            print('  %04x %08x %-26s %-18s PA9 bit: %s' % (target, pc, name, file, 'kept as read' if kept & PA9 else 'cleared' if zeros(value) & PA9 else 'SET (the strobe)' if strip(name) == 'strobe_pulse' else 'NOT PROVEN'))
        setup = file == EXPERIMENT_FILE and strip(name) == SETUP_FUNCTION      # its bits: checked in 1
        must_keep = FORBIDDEN.get(bank(target), 0) | (PB6 if bank(target) == 1 and not (file == EXPERIMENT_FILE and target == 0x8004) and not setup else 0)
        if not setup and not (file == EXPERIMENT_FILE and strip(name) in MOTOR_FUNCTIONS and target in MOTOR_BITS):
            must_keep |= {0: PA3, 3: PD0, 4: PE10 | PE11}.get(bank(target), 0)
        if not (file == EXPERIMENT_FILE and strip(name) in HEAD_FUNCTIONS):
            must_keep |= HEAD_PINS.get(bank(target), 0) & ~((PD13 | PD15) if file == SENSOR_FILE and bank(target) == 3 else 0)
        if must_keep & ~kept: problems.append(f'{pc:x} {name} ({file}): {target:04x} bits {must_keep & ~kept:04x} of the other printer pins are not kept as read')
    banks = defaultdict(int)
    for pc, (name, file, target, value) in mine.items():
        if target is not None and is_pin_register(target): banks['ABCDE?'[min(bank(target), 5)]] += 1
    print('  constant-target writes to pin registers per bank: ' + ', '.join('%s %d' % kv for kv in sorted(banks.items())) +
          '; every one keeps PA3 / PB0 PB1 PB5 PB6 / PD0 PD13 PD15 / PE10 PE11 PE15 as read (but pb6_high/pb6_low for PB6 and the motor functions for the phases) unless listed under problems')

    print('\n4. other code: writes to pin registers of banks A, B, D, E, and writes with a computed target')
    seen = defaultdict(list)
    for pc, (name, file, target, value) in sorted(mine.items()):
        if file in (EXPERIMENT_FILE, SENSOR_FILE, CAPTURE_FILE) or file in SILENT_FILES: continue
        if target is not None and not (is_pin_register(target) and bank(target) in (0, 1, 3, 4)): continue
        in_doom = 'same in DOOM' if (strip(name), target, comparable(value)) in doom_set else 'writes back what it read' if no_op(target, value) else ''
        seen[(name, file, target, in_doom)].append((pc, value))
        if not in_doom: problems.append(f'{pc:x} {name} ({file}): write to {"computed target" if target is None else "%04x" % target} ({describe(value)}) has no equal in the DOOM image')
    for (name, file, target, in_doom), entries in sorted(seen.items(), key=lambda kv: (kv[0][1], kv[0][0], kv[0][2] or 0)):
        effects = sorted({describe(value) for pc, value in entries})
        print('  %-28s %-18s %-9s %d site(s)  %s  [%s]' % (name, file, 'computed' if target is None else '%04x' % target, len(entries),
              in_doom or 'NOT IN DOOM', '; '.join(effects)))

    print('\nproblems: ' + ('none' if not problems else ''))
    for p in problems: print('  ' + p)
    return 1 if problems else 0

if __name__ == '__main__':
    sys.exit(main())
