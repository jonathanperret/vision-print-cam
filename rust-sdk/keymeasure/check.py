"""One emulator run of run_emu_checks.sh."""
import re, subprocess, sys
from itertools import combinations
sys.path.insert(0, '../../re/keys')
from ladder import THIS, together

# the emulator's own-resistor wiring uses the values measured on the camera in test K1 (re/keys/README.md), the chain the older ones
K1 = {"POWER": 6, "UP": 131.4, "SHUTTER": 254.3, "BACK": 513.8, "M": 705.0, "PRINT": 787.0, "DOWN": 913.8}

mode = sys.argv[1]
EMU = '../../emu-rs/target/release/vpcemu-rs'
KEYS = ['UP', 'SHUTTER', 'BACK', 'M', 'PRINT', 'DOWN']
steps = [(k,) for k in KEYS] + list(combinations(KEYS, 2)) + [('DOWN', 'BACK', 'M'), ('DOWN', 'BACK', 'PRINT'), ('BACK', 'M', 'PRINT')]
args, t = [], 4.5
if mode == 'poweroff':
    args, t = ['--key', '5:POWER:4'], 10
else:
    for s in steps:
        for i, k in enumerate(s):                    # one finger after the other, 0.15 s apart
            args += ['--key', f'{t + .15 * i:.2f}:{k}:{2.8 - .15 * i:.2f}']
        t += 3.6
    args += ['--shot', f'{4.5 + 3.6 * 9 + 1:.1f}:emu-out/{mode}-hold.png']
    live = t + 1
    # then the live page: DOWN held, BACK joins and leaves
    args += ['--key', f'{live}:DOWN:3', '--key', f'{live + 1}:BACK:1', '--shot', f'{live + 1.6:.1f}:emu-out/{mode}-table.png', '--key', f'{live + 4}:SHUTTER:0.4']
    t = live + 5.5
noise = [] if mode == 'poweroff' else ['--key-noise', '3']
r = subprocess.run([EMU, 'run', 'build/keymeasure.manifest.json', '--ladder', mode if mode != 'poweroff' else 'last', *noise, '--seconds', str(t),
                    '--wtrace', f'emu-out/{mode}.writes', *args], capture_output=True, text=True, errors='replace')
log = r.stderr
open(f'emu-out/{mode}.log', 'w').write(log)
lines = [m[1] for m in re.finditer(r'\[uart[^\]]*\] (.*)', log)]
problems = []
if mode == 'poweroff':
    if 'power-off' not in log:
        problems.append('POWER held 3 s did not turn the camera off')
else:
    want = {'own': 'OWN RESISTORS', 'chain': 'CHAIN', 'last': 'NEITHER MODEL'}[mode]
    verdict = [l for l in lines if l.startswith('KM verdict')]
    if len(verdict) != 2 or any(not l.startswith(f'KM verdict {want};') for l in verdict):
        problems.append(f'verdict: {verdict}')
    table = {}
    for l in lines:
        m = re.fullmatch(r'KM (\S+) (\d+) (\d+) (\d+) ([\d.]+) ([\d.]+) ([\d.]+)', l)
        if m:
            table[m[1]] = [float(x) for x in m.groups()[1:]]
    if len(table) != 25:
        problems.append(f'{len(table)} rows')
    if mode != 'last':
        for s in steps:
            row = next((v for k, v in table.items() if set(k.split('+')) == set(s)), None)
            v = together(s, K1 if mode == 'own' else THIS, mode)
            if row is None or abs(row[3] - v) > 1.6:
                problems.append(f'{s}: {row}, expected {v:.1f}')
        live = [l.split(None, 3)[3] for l in lines if l.startswith('KM live')]
        if live[:4] != ['DOWN', 'DOWN+BACK' if 'DOWN+BACK' in live else 'BACK+DOWN', 'DOWN', 'NOTHING']:
            problems.append(f'live: {live}')
    size = sum(len(l) + 1 for l in lines[-1 - next(i for i, l in enumerate(reversed(lines)) if l.startswith('KM table')):])
    if size > 4000:
        problems.append(f'the table is {size} bytes, the log ring holds 4096')
# Pin levels it changed, banks A to E at 0x8000..0x8010 (SDK research/gpio.md): only PA7 (the UART) and PE2 (the screen's command/data line).
# Every pin of the print head and the motor is in these banks (PB5, PB6, PA9, PD0, PD13, PD15, PE10, PE11, PA3).
pins = {}
for l in open(f'emu-out/{mode}.writes'):
    _, _, reg, old, new = l.split()[:5]
    if 0x8000 <= int(reg, 16) <= 0x8010:
        pins[int(reg, 16)] = pins.get(int(reg, 16), 0) | int(old, 16) ^ int(new, 16)
pins = {r: v for r, v in pins.items() if v}
if pins != {0x8000: 1 << 7, 0x8010: 1 << 2}:
    problems.append('pins changed: ' + ', '.join(f'{r:x}={v:x}' for r, v in pins.items()))
with open(f'emu-out/{mode}.txt', 'w') as f:
    print(f'== {mode}', file=f)
    for l in lines:
        if l.startswith(('KM verdict', 'KM live', 'KM down DOWN', 'keymeasure')) and mode != 'poweroff':
            print('  ', l, file=f)
    for p in problems:
        print('PROBLEM', p, file=f)
    if not problems:
        print('OK', file=f)
