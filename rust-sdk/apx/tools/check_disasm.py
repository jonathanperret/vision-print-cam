#!/usr/bin/env python3
"""Static check of the built image: every l.mtspr in the image's listing (build/NAME.disasm), with the register it writes and what it does to each bit.
Host only.

    python3 check_disasm.py            report; exit status 1 if a rule is broken
    python3 check_disasm.py -v         also list every write site of printhead.rs

How each write is read from the listing: ../../tools/spr_flow.py (which bits it keeps as read, sets, clears or leaves unknown).

Rules (first written for the C programs photo-print and preview; 1s and 1c are for the sensor and capture files):
  0. PA9 is SET in exactly one place in the whole image: strobe_pulse's write of 0x8000; that function compares its argument with the
     cap (120 = 0x78) and reads PB6 (0x8004 bit 6) before that write, and clears bit 9 again after it (a pattern check on its listing).
     PB5 is changed only by head_latch, PD13/PD15 (0x800c and bank D configuration registers) only by head_shift_pass, head_pins_setup and
     head_pins_restore, 0x8348 (bits 0..2 only) and 0x9094 (bit 7 only) only by i2c_off and the two restores.
  1. code from printhead.rs: every write has a constant target, one of the registers of check_writes.py's PRINTER list. For the bank A
     pin registers the value must be the register just read with at most: PA9's bit cleared (never set, never unknown) except in 0x8380
     where it may only be set; PA6's and PA7's bits set, cleared or taken from the entry snapshot as the rule table says, but in 0x8000
     kept as read, but PA3's bit, which may be set or cleared. Every other bit of bank A is kept as read. In bank B only 0x8004, every
     bit kept as read but PB6's; exactly one write site in the whole image sets PB6 (pb6_high in pst_job). In bank D only 0x800c bit 0
     (PD0), in bank E only 0x8010 bits 10 and 11 (PE10, PE11), set or cleared, one bit per write.
  1b. motor phases (printer3): the writes that change a phase bit are exactly the expected set: motor_half_step has 2 sites per phase
     (set, clear), motor_all_off 1 per phase (clear), in the stock order PD0, PE10, PA3, PE11; no other function of the image has a
     constant-target write to a pin register of bank A, D or E that does not keep the phase bits as read.
  1s. code from sensor.rs (preview's rule 1): every write has a known target; pin registers only in bank D; in those, bit 0 (PD0)
     is always "same as read"; no register outside SENSOR of check_writes.py; no bits outside that list's masks.
  1c. code from capture.rs (preview's rule 1b): every write has a known target in CAPTURE; no pin register; in 0x8840 only bit 27
     and in 0x4800 only bit 14 are not "same as read".
  2. code from the files of SILENT_FILES: no l.mtspr at all. The two stock loops are byte-identical to re/stock-211646-app.bin at
     0x020499c0 and 0x020272d8 and sit at the same address modulo 64.
  3. PA9 in the whole image: every write with the constant target 0x8000 (level), 0x8080 (pull-up) or 0x81c0 (force-high) keeps bit 9
     as read from that register or clears it. Every write to a pin register of bank B, D or E with a constant target keeps the bits of
     PB0 PB1 PB5 PB6, PD0 PD13 PD15, PE10 PE11 PE15 as read, and every bank A one keeps PA3 (PD13/PD15: but in sensor.rs, the
     sensor's bus).
  4. all other code (the SDK, libc): every write to a pin register of bank A, B, D or E, and every write whose target is not a
     constant, either is listed as a write site in ../../tools/sdk_writes.txt (same function, file, target and bit effect),
     or writes back exactly the value it has just read from that register. The writes with a computed target are listed:
     the data-flow pass cannot name their register, so for those the proof is the listed function plus the emulator trace.
"""
import re, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from check_writes import PRINTER, FORBIDDEN, TOOLCHAIN, IMAGE_ELF, EXPERIMENT_FILE, SILENT_FILES, PA9, PA7, PA6, PB6, is_pin_register, bank, where
from check_writes import SENSOR, CAPTURE, SENSOR_FILE, CAPTURE_FILE, JPEG, JPEG_FILE, MIC, MIC_FILE
from sdk_writes import Allowed, strip
from spr_flow import LINE, M, describe, zeros, image as _image
from check_writes import PA3, PD0, PE10, PE11, MOTOR_BITS, MOTOR_FUNCTIONS, PB5, PD13, PD15, HEAD_FUNCTIONS, HEAD_PINS, I2C_REGS, SETUP_FUNCTION, SETUP_PINS

CAP = 0x78                 # printhead.rs MAX_PULSE; an image with the feature print-modes sets 201

def image(disasm, elf): return _image(disasm, elf, where)

STOCK_LOOPS = (('pst_stock_delay20', 0x020499c0, 16), ('pst_stock_delay_ms', 0x020272d8, 15), ('pst_stock_delay500', 0x02049984, 15))
def stock_loops(disasm, problems):
    """bytes of the two copied loops against the stock application image"""
    stock = (HERE.parents[2] / 're' / 'stock-211646-app.bin').read_bytes()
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
    disasm = IMAGE_ELF.with_name(IMAGE_ELF.stem.removesuffix('-linked') + '.disasm')
    mine = image(disasm, IMAGE_ELF)
    allow = Allowed()
    def no_op(target, value): return value[1] == M and (value[0] == 'same' or (target is not None and value[0] == target))
    problems = []
    print(f'{IMAGE_ELF.stem}: {len(mine)} l.mtspr instructions')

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
    for pc, name, file in pa9_sets: print('  %08x %s (%s)%s' % (pc, name, file, '   computed target: SDK code, covered by rule 4 (a listed write site)' if mine[pc][2] is None else ''))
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
    cap = any(m == 'l.ori' and o.replace(' ', '').endswith(',r0,0x%x' % CAP) for m, o in before) and any(m in ('l.sfgtu', 'l.sfleu', 'l.sfgtui', 'l.sfleui') for m, o in before)
    pb6 = any(m == 'l.ori' and o.replace(' ', '').endswith(',r0,0x8004') for m, o in before) and any(m == 'l.andi' and o.replace(' ', '').endswith(',0x40') for m, o in before)
    delay = any(m == 'l.jal' and 'pst_stock_delay20' in line for line in text[start:start + len(body) + 1] for m in ['l.jal'] if 'l.jal' in line)
    clear = any(m == 'l.xori' and o.replace(' ', '').endswith(',r0,-513') for m, o in after)
    print('  strobe_pulse: cap compare with 0x%x before the set: %s; PB6 read (0x8004 & 0x40) before the set: %s; calls pst_stock_delay20: %s; '
          'bit 9 cleared (xori -513) after the set: %s' % (CAP, cap, pb6, delay, clear))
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

    for own, registers in ((JPEG_FILE, JPEG), (MIC_FILE, MIC)):
        print('\n1j. ' + own)
        count = 0
        for pc, (name, file, target, value) in sorted(mine.items()):
            if file != own: continue
            count += 1
            if target not in registers: problems.append(f'{pc:x} {name}: writes {"a computed target" if target is None else "%04x" % target}, not a register of {own}'); continue
            allowed = registers[target][0]
            if allowed != M and not (value[0] == target and (value[1] | allowed) == M):
                problems.append(f'{pc:x} {name}: {target:04x} bits outside {allowed:08x} are not kept as read ({describe(value)})')
        print(f'  {count} l.mtspr instructions')

    print('\n2. ' + ', '.join(SILENT_FILES))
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
        if file in (EXPERIMENT_FILE, SENSOR_FILE, CAPTURE_FILE, JPEG_FILE, MIC_FILE) or file in SILENT_FILES: continue
        if target is not None and not (is_pin_register(target) and bank(target) in (0, 1, 3, 4)): continue
        listed = 'listed' if allow.site(name, file, target, value) else 'writes back what it read' if no_op(target, value) else ''
        seen[(name, file, target, listed)].append((pc, value))
        if not listed: problems.append(f'{pc:x} {name} ({file}): write to {"computed target" if target is None else "%04x" % target} ({describe(value)}) is not a listed write site')
    for (name, file, target, listed), entries in sorted(seen.items(), key=lambda kv: (kv[0][1], kv[0][0], kv[0][2] or 0)):
        effects = sorted({describe(value) for pc, value in entries})
        print('  %-28s %-18s %-9s %d site(s)  %s  [%s]' % (name, file, 'computed' if target is None else '%04x' % target, len(entries),
              listed or 'NOT LISTED', '; '.join(effects)))

    print('\nproblems: ' + ('none' if not problems else ''))
    for p in problems: print('  ' + p)
    return 1 if problems else 0

if __name__ == '__main__':
    sys.exit(main())
