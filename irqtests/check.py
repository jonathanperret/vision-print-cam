#!/usr/bin/env python3
"""aggregate OUT < write trace; check: the logs and the writes of the runs of run_emu_checks.sh (what each run must show is below)."""
import json, re, sys
from pathlib import Path
OUT = Path(__file__).resolve().parent / 'emu-out'
if sys.argv[1] == 'aggregate':
    regs = {}
    for line in sys.stdin:
        p = line.split()
        reg, old, new = int(p[2], 16), int(p[3], 16), int(p[4], 16)
        r = regs.setdefault(f'{reg:04x}', [0, 0, 0, 0])            # writes, bits that rose, bits that fell, last value
        r[0] += 1; r[1] |= new & ~old; r[2] |= old & ~new; r[3] = new
    Path(sys.argv[2]).write_text(json.dumps(regs)); sys.exit()

bad = 0
def expect(run, ok, what):
    global bad
    print(('ok      ' if ok else 'PROBLEM ') + run + ': ' + what); bad += not ok
def has(run, *patterns):
    text = (OUT / f'{run}.log').read_text()
    for p in patterns: expect(run, re.search(p, text) is not None, p)
def lacks(run, pattern): expect(run, not re.search(pattern, (OUT / f'{run}.log').read_text()), 'no ' + pattern)

good = [r'I4 RESULT: vector 50 reached; .*vector 50; return address exact; flags restored by l.rfe; registers the hardware gives back 00000000',
        r'8 of 8 came back intact', r'I8 screen DMA too: 4000 interrupts', 'main part finished']
measured = [r'a 2@50 3@50; b 2@80 3@80; c 3@80 2@50; d 2@80 3@50', r'e 2@50 3@50; f 2@80 3@80; g 2@50 3@80n; h 2@80 3@50;']      # as on the camera
has('plain', *good, *measured, r'I5 RESULT: vector 80 reached; .*gives back 8aaabffc .*entry registers are the program', 'it holds flags, so it is')
# registers wiped on entry and never given back: only the runs where 0x80 never interrupts the program itself (a, e, g) come back intact
has('nobank', good[0], good[2], good[3], '3 of 8 came back intact', *measured, r'I1 as found: 4804 = 00000080', r'I5 RESULT: vector 80 reached; .*gives back 00000000 .*entry registers are OTHERS')
has('noflags', r'flags NOT restored', 'I8 SKIPPED', 'main part finished')
has('nopreempt', *good, r'c 2@50 3@80; d 3@50 2@80', r'e 2@50 3@50n; f 2@80 3@80n; g 2@50 3@80; h 2@80 3@50;')
has('never', r'I4 RESULT: vector 50 NOT reached; with both enable bits: not taken', r'I5 RESULT: vector 80 NOT reached', 'I7 SKIPPED', 'I8 SKIPPED', 'main part finished')
has('risky', r'I6 0011 = ', r'I6 040a = ', r'I6 RESULT: every register', r'---- irqtests, page 1 of')
has('stall', r'I6 reading 0011 .*last line', 'the CPU stops'); lacks('stall', r'I6 0011 = ')
has('skip', r'I6 0002 = ', r'I6 RESULT: every register'); lacks('skip', r'I6 reading 0011')
has('pb6high', 'ABORT: the print head supply reads high'); lacks('pb6high', 'I4a')
has('poweroff', 'power off requested', '(?i)power(ed)?[- ]off')

# Writes. Pins that must not move: PA3; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15. PA9 may only fall in level, pull-up, force-high.
KEEP = {0: 0x0008, 1: 0x0063, 3: 0xa001, 4: 0x8c00}
MINE = {0x18, 0x50, 0x40, 0x2000, 0x4800, 0x4804, 0x98b0, 0x98b4, 0x9820, 0x9824, 0x9828, 0x9830, 0x9834, 0x9838}
other = set(json.loads((Path(__file__).parent / 'printer1-writes.json').read_text()))       # what printer1, which ran on the camera, writes
for path in sorted(OUT.glob('*.json')):
    run = path.stem
    if run == 'printer1': continue      # left by an older version
    problems = []
    for name, (n, rose, fell, last) in json.loads(path.read_text()).items():
        reg = int(name, 16)
        if reg not in MINE and name not in other: problems.append(f'{name}: written {n} times, not by printer1')
        if 0x8000 <= reg <= 0x83ff and (reg < 0x8340 or reg >= 0x8380):
            bank = (reg & 0x3f) >> 2
            if (rose | fell) & KEEP.get(bank, 0): problems.append(f'{name}: a printer, lamp or PE15 pin bit changed')
            if reg in (0x8000, 0x8080, 0x81c0) and rose & 0x200: problems.append(f'{name}: PA9 rose')
        if 0x9000 <= reg <= 0x900c or 0x9244 <= reg <= 0x927c: problems.append(f'{name}: flash controller')
        if reg == 0x4800 and rose & ~0xc: problems.append(f'4800: enabled lines {rose:08x}')
    expect(run, not problems, 'writes ' + ('; '.join(problems) or 'only what is allowed'))
print('PROBLEMS: %d' % bad if bad else 'all checks passed'); sys.exit(bad != 0)
