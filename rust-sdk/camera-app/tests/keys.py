#!/usr/bin/env python3
"""Settings, "Calibrate keys", in the emulator: owners of three cameras go through it, then the games are driven with what it wrote.
    second  the second camera; another key first, then three keys at once, and POWER leaves
    other   a camera on which M beside UP is not found without a calibration, with some noise; PRINT and DOWN beside UP cannot be told on it
    skipped UP alone held where UP and M are asked for: that pair is left out
    Sunday Drive and DOOM on `other`: UP with M turns right with the calibration
Checks the logs, the cards and the games' pictures. Pictures and logs in emu-out/keys-*. Run by run_emu_checks.sh."""
import os, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
os.chdir(Path(__file__).resolve().parent.parent)
sys.path.insert(0, '../launcher/tools')
from card_image import Card
from PIL import Image, ImageChops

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
    keys, t = [], 3
    def key(at, n, d=.1): keys.append((at, n, d))
    for _ in range(5): key(t, 'DOWN'); t += .25
    key(t, 'SHUTTER'); t += .6
    for _ in range(3): key(t, 'UP'); t += .3
    shots = [(t + .1, f'{name}-list')]; t += .3
    key(t, 'SHUTTER'); t += .8
    for i, held in enumerate([('UP',), ('DOWN',), ('BACK',), ('M',), ('PRINT',), ('SHUTTER',), *PAIRS]):
        if i == 0: key(t, 'M', .5); shots.append((t + .4, f'{name}-odd')); t += .8
        if i in (0, 5, 6): shots.append((t + 1.2, f'{name}-step{i + 1}'))
        if i == 6 and skip: key(t, 'UP', 31); t += 32.8; continue
        for j, n in enumerate(held): key(t + .1 * j, n, round(2.1 - .1 * j, 2))
        t += 2.6
    t += .5; key(t, 'UP', 2); key(t + .3, 'M', 1.5); key(t + .7, 'PRINT', .8); shots.append((t + 1.2, f'{name}-try')); t += 2.5
    key(t, 'POWER', .15); shots.append((t + 1, f'{name}-back')); t += 1.2
    key(t, 'BACK'); shots.append((t + .8, f'{name}-menu')); t += 1
    after = Path(f'{S}/card-keys-{name}.img')
    after.unlink(missing_ok=True)
    log = emu(name, 'build/camera.elf', t, keys, shots, values, '--timer3', '--te-ms', '16.7', '--sensors', '--dvp', '--adc1', '812', '--key-noise', str(noise),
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


def game(name, program, card, seconds, keys, *args):
    log = emu(name, program, seconds, keys, [(seconds - .1, name)], OTHER, '--sd', f'{S}/{card}.img', *args)
    if ('calibration read from the card' in log) != ('without' not in name): problems.append(f'{name}: calibration read or not, wrongly')
    if 'doom' in name and 'E1M1: ' not in log: problems.append(f'{name}: no level')
    return Image.open(f'{S}/keys-{name}.png').convert('RGB')


def drive(name, card, *held):
    return game(name, '../drive/build/drive.elf', card, 7.4, [(3, 'SHUTTER', .2), (4, 'SHUTTER', .2), (5, 'UP', 2.4), *[(6.5, k, .9) for k in held]], '--timer3', '--adc1', '812')


def doom(name, card, *held):
    return game(name, '../../doom/image/build/doom.elf', card, 11.1, [*[(t, 'SHUTTER', .2) for t in (4, 5, 6, 7)], (10, 'UP', 1.4), *[(10.4, k, 1) for k in held]])


def differ(a, b):
    return 1 - ImageChops.difference(a, b).convert('L').histogram()[0] / (320 * 240)


with ThreadPoolExecutor(3) as pool:
    for job in [pool.submit(calibrate, 'skipped', SECOND, True), pool.submit(calibrate, 'second', SECOND), pool.submit(calibrate, 'other', OTHER, False, 2)]:
        job.result()
    Card().save(Path(f'{S}/card-keys-none.img'))
    for name, files in [('card-keys-doom', {'KEYS.CFG': ''.join(f'{k}={v}\n' for k, v in OTHER.items()).encode()}), ('card-keys-doom-none', {})]:
        card = Card()
        card.add(card.add(card.root, 'APPS'), 'doom1.wad', Path('../../doom/image/build/doom1.wad').read_bytes())
        for file, data in files.items(): card.add(card.root, file, data)
        card.save(Path(f'{S}/{name}.img'))
    if Path(f'{S}/card-keys-other.img').exists():
        jobs = [pool.submit(drive, *a) for a in [('drive-right', 'card-keys-other', 'M'), ('drive-ahead', 'card-keys-other'), ('drive-without', 'card-keys-none', 'M')]]
        jobs += [pool.submit(doom, *a) for a in [('doom-right', 'card-keys-doom', 'M'), ('doom-left', 'card-keys-doom', 'BACK'), ('doom-ahead', 'card-keys-doom'),
                                                 ('doom-fire-right', 'card-keys-doom', 'SHUTTER', 'M'), ('doom-without', 'card-keys-doom-none', 'M')]]
        right, ahead, without, *d = [j.result() for j in jobs]
        if min(differ(right, ahead), differ(right, without)) < .3: problems.append('drive: M beside UP does not turn with the calibration')
        if min(differ(d[0], d[2]), differ(d[0], d[1]), differ(d[1], d[2]), differ(d[3], d[2])) < .3: problems.append('doom: UP with M, BACK, or SHUTTER and M does not turn')
print(*problems or ['keys: as expected'], sep='\n')
sys.exit(bool(problems))
