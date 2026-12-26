#!/usr/bin/env python3
"""Settings, "Calibrate keys", in the emulator: owners of three cameras go through it.
    second  the second camera; another key first, then three keys at once, and POWER leaves
    other   a camera on which M beside UP is not found without a calibration, with some noise; PRINT and DOWN beside UP cannot be told on it
    skipped UP alone held where UP and M are asked for: that pair is left out
Checks the logs and the cards. That programs then read the file is apx::multikeys', the same for all of them. Pictures and logs in emu-out/keys-*. Run by run_emu_checks.sh."""
import os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
os.chdir(Path(__file__).resolve().parent.parent)

EMU, S = '../../emu/target/release/vpcemu', 'emu-out'
SECOND = dict(UP=133, DOWN=915, BACK=512, M=705, PRINT=787.1, SHUTTER=254)
OTHER = dict(UP=128.5, DOWN=910, BACK=508, M=697, PRINT=781, SHUTTER=250)
PAIRS = [('UP', 'M'), ('UP', 'BACK'), ('UP', 'PRINT'), ('UP', 'DOWN')]
problems = []


def emu(name, program, seconds, keys, shots, values, *args):
    a = [EMU, program, '--seconds', f'{seconds:.1f}', *args]
    for n, v in values.items(): a += ['--key-value', f'{n}={v}']
    for at, n in shots: a += ['--shot', f'{at:.2f}:{S}/keys-{n}.png']
    for t, n, d in keys: a += ['--key', f'{t:.2f}:{n}:{d}']
    r = subprocess.run(a, capture_output=True, text=True, errors='replace')
    log = r.stderr + r.stdout
    Path(f'{S}/keys-{name}.log').write_text(log)
    if 'PANIC' in log: problems.append(f'{name}: panic')
    return log


def calibrate(name, values, skip=False, noise=0):
    keys, t, waits = [], 3, ['--skip', '1.2:2.9']
    def key(at, n, d=.1): keys.append((at, n, d))
    for _ in range(5): key(t, 'DOWN'); t += .25
    key(t, 'SHUTTER'); t += .6
    for _ in range(3): key(t, 'UP'); t += .3
    shots = [(t + .1, f'{name}-list')]; t += .3
    key(t, 'SHUTTER'); t += .8
    for i, held in enumerate([('UP',), ('DOWN',), ('BACK',), ('M',), ('PRINT',), ('SHUTTER',), *PAIRS]):
        if i == 0: key(t, 'M', .5); shots.append((t + .4, f'{name}-odd')); t += .8
        if i in (0, 5, 6): shots.append((t + 1.2, f'{name}-step{i + 1}'))
        if i == 6 and skip: key(t, 'UP', 31); waits += ['--skip', f'{t + 2:.1f}:{t + 29:.1f}']; t += 32.8; continue
        for j, n in enumerate(held): key(t + .1 * j, n, round(2.1 - .1 * j, 2))
        t += 2.6
    t += .5; key(t, 'UP', 2); key(t + .3, 'M', 1.5); key(t + .7, 'PRINT', .8); shots.append((t + 1.2, f'{name}-try')); t += 2.5
    key(t, 'POWER', .15); shots.append((t + 1, f'{name}-back')); t += 1.2
    key(t, 'BACK'); shots.append((t + .8, f'{name}-menu')); t += 1
    after = Path(f'{S}/card-keys-{name}.img')
    after.unlink(missing_ok=True)
    log = emu(name, 'build/camera.elf', t, keys, shots, values, '--timer3', '--te-ms', '16.7', '--sensors', '--dvp', '--adc1', '812', '--key-noise', str(noise), *waits,
              '--sd', f'{S}/card-keys.img', '--sd-out', str(after))
    m = re.search(rb'UP=[\d.]+\n(?:[A-Z+]+=[\d.]+\n)+', after.read_bytes()) if after.exists() else None
    if not m: return problems.append(f'{name}: nothing on the card')
    found = {k: float(v) for k, v in (l.split('=') for l in m[0].decode().split())}
    wanted = dict(values)
    for pair in PAIRS[:2]:
        wanted['+'.join(pair)] = 1023 / (1 + sum(1023 / values[k] - 1 for k in pair))
    if skip: del wanted['UP+M']
    limit = .7 if noise else .3
    problems.extend(f'{name}: {k} is {found.get(k)}, not {v:.1f}' for k, v in wanted.items() if abs(found.get(k, 0) - v) > (limit if '+' not in k else .7))
    told = values is SECOND and not skip        # PRINT and DOWN beside UP, only on the camera that tells them from M and from UP alone
    if not skip and any((k in found) != told for k in ('UP+PRINT', 'UP+DOWN')): problems.append(f'{name}: UP with PRINT or DOWN kept or not, wrongly: {found}')
    if skip and ('UP+M' in found or 'keys: step 7 not found' not in log): problems.append(f'{name}: a pair that was not held: {found}')
    words = ['keys: step 10', 'keys: saved Ok', 'page menu'] + (['keys: 0101001'] if told else []) + ([] if skip else ['keys: 0001001'])
    problems.extend(f'{name}: no "{w}" in the log' for w in words if w not in log)


with ThreadPoolExecutor(3) as pool:
    for job in [pool.submit(calibrate, 'skipped', SECOND, True), pool.submit(calibrate, 'second', SECOND), pool.submit(calibrate, 'other', OTHER, False, 2)]:
        job.result()
print(*problems or ['keys: as expected'], sep='\n')
sys.exit(bool(problems))
