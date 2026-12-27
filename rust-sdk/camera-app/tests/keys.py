#!/usr/bin/env python3
"""Settings, "Calibrate keys", in the emulator: the second camera's owner goes through it. Another key first, then the six and the four pairs;
then three keys at once; POWER leaves the page, BACK the settings. Checks the log and the file on the card. Other cameras, noise and a pair that is not held are
apx::calibrator's, tested on the computer (../../ladder-test); that programs then read the file is apx::multikeys', the same for all of them.
Pictures and log in emu-out/keys*. Run by run_emu_checks.sh."""
import os, re, subprocess, sys
from pathlib import Path
os.chdir(Path(__file__).resolve().parent.parent)

EMU, S = '../../emu/target/release/vpcemu', 'emu-out'
VALUES = dict(UP=133, DOWN=915, BACK=512, M=705, PRINT=787.1, SHUTTER=254)
PAIRS = [('UP', 'M'), ('UP', 'BACK'), ('UP', 'PRINT'), ('UP', 'DOWN')]
HOLD, NEXT = 1.65, 1.9       # a step ends after 1.4 s; from one step to the next
problems, keys, shots = [], [], []


def key(at, name, held=.1): keys.append((at, name, held))


t = 3
for _ in range(5): key(t, 'DOWN'); t += .25
key(t, 'SHUTTER'); t += .6
for _ in range(3): key(t, 'UP'); t += .3
shots.append((t + .1, 'list')); t += .3
key(t, 'SHUTTER'); t += .8
key(t, 'M', .5); shots.append((t + .4, 'odd')); t += .8
for i, held in enumerate([('UP',), ('DOWN',), ('BACK',), ('M',), ('PRINT',), ('SHUTTER',), *PAIRS]):
    if i in (0, 5, 6): shots.append((t + 1.2, f'step{i + 1}'))
    for j, n in enumerate(held): key(t + .1 * j, n, round(HOLD - .1 * j, 2))
    t += NEXT
key(t, 'UP', 1.2); key(t + .3, 'M', .9); key(t + .6, 'PRINT', .5); shots.append((t + 1, 'try')); t += 1.5
key(t, 'POWER', .15); shots.append((t + .7, 'back')); t += .8
key(t, 'BACK'); t += .5

after = Path(f'{S}/card-keys-after.img')
after.unlink(missing_ok=True)
a = [EMU, 'build/camera.elf', '--seconds', f'{t:.1f}', '--timer3', '--te-ms', '16.7', '--sensors', '--dvp', '--adc1', '812', '--skip', '1.2:2.9',
     '--sd', f'{S}/card-keys.img', '--sd-out', str(after)]
for n, v in VALUES.items(): a += ['--key-value', f'{n}={v}']
for at, n in shots: a += ['--shot', f'{at:.2f}:{S}/keys-{n}.png']
for at, n, held in keys: a += ['--key', f'{at:.2f}:{n}:{held}']
r = subprocess.run(a, capture_output=True, text=True, errors='replace')
log = r.stderr + r.stdout
Path(f'{S}/keys.log').write_text(log)

m = re.search(rb'UP=[\d.]+\n(?:[A-Z+]+=[\d.]+\n)+', after.read_bytes()) if after.exists() else None
found = {k: float(v) for k, v in (l.split('=') for l in m[0].decode().split())} if m else {}
wanted = {**VALUES, **{'+'.join(p): 1023 / (1 + sum(1023 / VALUES[k] - 1 for k in p)) for p in PAIRS}}
problems += [f'{k} is {found.get(k)} on the card, not {v:.1f}' for k, v in wanted.items() if abs(found.get(k, 0) - v) > (.7 if '+' in k else .3)]
# UP with M, then with PRINT too
problems += [f'no "{w}" in the log' for w in ('keys: step 10', 'keys: saved Ok', 'keys: 0001001', 'keys: 0101001', 'page menu') if w not in log]
if 'PANIC' in log: problems.append('panic')
print(*problems or ['keys: as expected'], sep='\n')
sys.exit(bool(problems))
