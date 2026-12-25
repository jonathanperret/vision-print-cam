"""The emulator runs of run_emu_checks.sh."""
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, '../launcher/tools')
from card_image import Card  # noqa: E402
from PIL import Image, ImageChops  # noqa: E402

EMU = '../../emu/target/release/vpcemu'
OUT = Path('emu-out')
KEYS = ['UP', 'DOWN', 'BACK', 'M', 'PRINT', 'SHUTTER']
USUAL = dict(UP=131.4, DOWN=913.8, BACK=513.8, M=705.0, PRINT=787.0, SHUTTER=254.3)
# a camera on which M beside UP was not found: UP alone reads less than 130
OTHER = dict(UP=128.5, DOWN=910.0, BACK=508.0, M=697.0, PRINT=781.0, SHUTTER=250.0)
# the second camera (2026-12-25), whose readings hardly move
SECOND = dict(UP=133.0, DOWN=915.0, BACK=512.0, M=705.0, PRINT=787.0, SHUTTER=254.0)
problems = []


def together(values, *keys):
    return 1023 / (1 + sum(1023 / values[k] - 1 for k in keys))


THREES = [('M', 'PRINT'), ('M', 'DOWN'), ('BACK', 'M'), ('BACK', 'PRINT'), ('BACK', 'DOWN')]


def script(start=2.5, first=(), up_stays=False):
    """The keys in the order asked for, two seconds each, then the page to try them: UP, with M for a second."""
    out, t = list(first), start
    if up_stays:            # UP is not let go between the pairs
        out += ['--key', f'{start + 6 * 2.7:.2f}:UP:10.2']
    for keys in [(k,) for k in KEYS] + [('UP', 'M'), ('UP', 'BACK'), ('UP', 'PRINT'), ('UP', 'DOWN')]:
        for i, k in enumerate(keys):
            out += ['--key', f'{t + .1 * i:.2f}:{k}:{2.1 - .1 * i:.2f}']
        t += 2.7
    return out + ['--key', f'{t + 1:.2f}:UP:3', '--key', f'{t + 2:.2f}:M:1',
                  '--key', f'{t + 5:.2f}:UP:3', '--key', f'{t + 6:.2f}:PRINT:1', '--key', f'{t + 9:.2f}:UP:2', '--key', f'{t + 9.4:.2f}:SHUTTER:1.6', '--key', f'{t + 9.8:.2f}:M:1.2',
                  '--key', f'{t + 11.5:.2f}:UP:2.5', '--key', f'{t + 12:.2f}:DOWN:1',
                  '--key', f'{t + 14.5:.2f}:SHUTTER:2.6', '--key', f'{t + 15:.2f}:PRINT:.6', '--key', f'{t + 16:.2f}:PRINT:1', '--key', f'{t + 16.4:.2f}:M:.6',
                  # UP and two more
                  '--key', f'{t + 18:.2f}:UP:6', *[x for i, (one, two) in enumerate(THREES) for x in ('--key', f'{t + 18.5 + i:.2f}:{one}:.8', '--key', f'{t + 18.8 + i:.2f}:{two}:.3')]], t


def emu(name, program, seconds, *args, values=None):
    values = [x for k, v in (values or {}).items() for x in ('--key-value', f'{k}={v}')]
    r = subprocess.run([EMU, program, '--seconds', str(seconds), '--shot', f'{seconds - .1:.1f}:{OUT}/{name}.png', *values, *args],
                       capture_output=True, text=True, errors='replace')
    (OUT / f'{name}.log').write_text(r.stderr)
    if 'PANIC' in r.stderr:
        problems.append(f'{name}: panic')
    return r.stderr


def config(path):
    """KEYS.CFG as it lies on the card image."""
    m = re.search(rb'UP=[\d.]+\n(?:[A-Z+]+=[\d.]+\n)+', Path(path).read_bytes()) if Path(path).exists() else None
    return {k: float(v) for k, v in (l.split('=') for l in m[0].decode().split())} if m else None


def calibrate(name, values):
    keys, t = script(up_stays=values is SECOND)
    log = emu(name, 'build/keycal.elf', round(t + 24.6, 1), '--sd', f'{OUT}/empty.img', '--sd-out', f'{OUT}/{name}.img', '--key-noise', '0' if values is SECOND else '2', *keys,
              *[x for i in range(10) for x in ('--shot', f'{2.45 + 2.7 * i + (.9 if i % 2 else 0):.2f}:{OUT}/{name}-step{i + 1}.png')], values=values)
    found = config(OUT / f'{name}.img')
    if not found:
        return problems.append(f'{name}: nothing on the card')
    wanted = {**values, 'UP+M': together(values, 'UP', 'M'), 'UP+BACK': together(values, 'UP', 'BACK')}
    for k, v in wanted.items():
        if abs(found.get(k, 0) - v) > .7:
            problems.append(f'{name}: {k} is {found.get(k)}, not {v:.1f}')
    tried = re.findall(r'KC try \d+: (\S+)', log)
    # PRINT and DOWN beside UP only on the camera that tells them from M and from UP alone
    print_too = values is SECOND
    if any((k in found) != print_too or (f'{k} is not clear' in log) == print_too for k in ('UP+PRINT', 'UP+DOWN')):
        problems.append(f'{name}: UP+PRINT kept or not, wrongly: {found}')
    if name == 'second' and 'UP+PRINT = 128' not in log:
        problems.append('second: UP+PRINT not measured')
    if ('UP+PRINT' in tried) != print_too or ('UP+DOWN' in tried) != print_too or 'UP+M+SHUTTER' not in tried or 'UP+M' not in tried:
        problems.append(f'{name}: found: {tried}')
    if any(tried.count(k) != print_too for k in ('UP+PRINT', 'UP+DOWN')):
        problems.append(f'{name}: PRINT or DOWN found where they are not held: {tried}')
    # the log names keys in the order of apx's Key::ALL
    threes = [sorted(k.split('+')) for k in tried if k.count('+') == 2 and 'UP' in k.split('+') and 'SHUTTER' not in k.split('+')]
    if threes != ([sorted(('UP', *pair)) for pair in THREES] if print_too else []):
        problems.append(f'{name}: UP and two more: {tried}')
    if 'SHUTTER+PRINT' not in tried or 'M+SHUTTER+PRINT' not in tried:
        problems.append(f'{name}: SHUTTER with PRINT, and M: {tried}')
    if tried[:7] != ['nothing', 'UP', 'UP+M', 'UP', 'nothing', 'UP', 'UP+PRINT' if print_too else 'nothing']:
        problems.append(f'{name}: not found one after the other as pressed: {tried}')


def wrong_key():
    # PRINT first where UP is asked for; and no card
    keys, t = script(5.0, ['--key', '2.5:PRINT:2'])
    log = emu('wrong', 'build/keycal.elf', round(t + 1, 1), '--shot', f'4:{OUT}/wrong-key.png', *keys)
    if 'KC UP = 131' not in log or 'KC saved: Err(NoCard)' not in log:
        problems.append('wrong: no calibration after a wrong key, or no word of the missing card')


def skipped():
    # UP alone where UP and M are asked for: computed, and said so
    keys, t = script()
    keys = keys[:keys.index('--key', 12)] + ['--key', '18.7:UP:31', '--key', '51.5:UP:2.1', '--key', '51.6:BACK:2', '--key', '54.2:UP:2.1', '--key', '54.3:PRINT:2', '--key', '56.9:UP:2.1', '--key', '57:DOWN:2']
    log = emu('skipped', 'build/keycal.elf', 62.5, '--sd', f'{OUT}/empty.img', '--sd-out', f'{OUT}/skipped.img', *keys)
    found = config(OUT / 'skipped.img') or {}
    if 'KC UP+M not found' not in log or 'UP+M' in found or 'UP+BACK' not in found:
        problems.append(f'skipped: a pair that was not held: {found}')


def leave():
    log = emu('leave', 'build/keycal.elf', 12, '--sd', f'{OUT}/empty.img', '--sd-out', f'{OUT}/leave.img', '--key', '2.5:UP:2', '--key', '5.5:POWER:4')
    if 'power-off' not in log or (OUT / 'leave.img').exists():
        problems.append('leave: POWER did not turn it off, or something was written')


def drive(name, card):
    """UP held, M too from 6.5 s on; returns the last picture. Seen on 2026-12-25: right with the calibration, left without."""
    log = emu(name, '../drive/build/drive.elf', 7.4, '--timer3', '--adc1', '812', '--sd', f'{OUT}/{card}.img', '--key', '3:SHUTTER:0.2', '--key', '4:SHUTTER:0.2',
              '--key', '5:UP:2.4', *(['--key', '6.5:M:0.9'] if 'straight' not in name else []), values=OTHER)
    if ('calibration read from the card' in log) != (card == 'other'):
        problems.append(f'{name}: calibration read or not, wrongly')
    return Image.open(OUT / f'{name}.png').convert('RGB')


def doom(name, card, *held):
    """The first level, then UP and these keys; returns the last picture."""
    keys = [x for t in (4, 5, 6, 7) for x in ('--key', f'{t}:SHUTTER:0.2')] + ['--key', '10:UP:1.4'] + [x for k in held for x in ('--key', f'10.4:{k}:1')]
    log = emu(name, '../../doom/image/doom.elf', 11.1, '--sd', f'{OUT}/{card}.img', *keys, values=OTHER)
    if 'E1M1: ' not in log or ('calibration read from the card' in log) != (card == 'doom-other'):
        problems.append(f'{name}: no level, or calibration read or not, wrongly')
    return Image.open(OUT / f'{name}.png').convert('RGB')


for old in OUT.glob('*'):
    old.unlink()
Card().save(OUT / 'empty.img')
for name, files in [('doom-other', {'KEYS.CFG': ''.join(f'{k}={v}\n' for k, v in OTHER.items()).encode()}), ('doom-empty', {})]:
    card = Card()
    card.add(card.add(card.root, 'APPS'), 'doom.wad', Path('../../doom/image/doom.wad').read_bytes())
    for file, data in files.items():
        card.add(card.root, file, data)
    card.save(OUT / f'{name}.img')
with ThreadPoolExecutor(3) as pool:
    for job in [pool.submit(calibrate, 'other', OTHER), pool.submit(calibrate, 'usual', USUAL), pool.submit(calibrate, 'second', SECOND), pool.submit(wrong_key), pool.submit(leave), pool.submit(skipped)]:
        job.result()
    jobs = [pool.submit(drive, *a) for a in [('drive-calibrated', 'other'), ('drive-straight', 'other'), ('drive-not', 'empty'), ('drive-not-straight', 'empty')]]
    jobs += [pool.submit(doom, *a) for a in [('doom-right', 'doom-other', 'M'), ('doom-left', 'doom-other', 'BACK'), ('doom-straight', 'doom-other'),
                                             ('doom-fire-right', 'doom-other', 'SHUTTER', 'M'), ('doom-not', 'doom-empty', 'M')]]
    turned, straight, not_turned, not_straight, *dooms = [j.result() for j in jobs]


def differ(a, b):
    return 1 - ImageChops.difference(a, b).convert('L').histogram()[0] / (320 * 240)


print(f'pictures against one without M: calibrated {differ(turned, straight):.0%}, not calibrated {differ(not_turned, not_straight):.0%}')
if min(differ(turned, straight), differ(turned, not_turned)) < .3:
    problems.append('drive: M beside UP does not turn with the calibration')
right, left, ahead, firing, missed = dooms
if min(differ(right, ahead), differ(right, left), differ(firing, ahead), differ(left, ahead)) < .3:
    problems.append('doom: UP with M, with BACK, or with SHUTTER and M does not turn with the calibration')
print(f'DOOM, right against straight ahead: calibrated {differ(right, ahead):.0%}, not calibrated {differ(missed, ahead):.0%}')
for p in problems:
    print('PROBLEM', p)
print('done' if problems else 'OK')
