#!/usr/bin/env python3
"""Uses the launcher in the emulator, as a person would, on cards made here; about a minute. Host only: no USB, no camera.

    python3 tools/check_emu.py [WORD...]      the sessions whose name has one of the words; default: all

Every program in Git is started from the list and must bring up the screen by itself. The emulator's card is a model made from the SDK's
driver: these runs say nothing about real cards. Output: emu-out/NAME.log, .png (the end) and
-before.png (before the last key).
"""
import re
import struct
import subprocess
import sys
import zlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from card_image import Card  # noqa: E402

ROOT, OUT = HERE.parents[2], HERE.parent / 'emu-out'
EMU, LAUNCHER = ROOT / 'emu/target/release/vpcemu', HERE.parent / 'build/LAUNCHER.APX'
PROGRAMS = {p.name: p for p in [*sorted(ROOT.glob('rust-sdk/*/build/*.APX')), ROOT / 'doom/image/DOOM.APX'] if p.name != 'LAUNCHER.APX'}
HELLO, DEMO = PROGRAMS['HELLO.APX'].read_bytes(), PROGRAMS['DEMO.APX'].read_bytes()
KERNEL = 0x023f2000, 0x023f8000
sessions = {}


def session(name, files, keys, expected, seconds, never=(), clip=False, writes=False, folder='APPS', **card):
    """`files`: name -> contents. `keys`: 'TIME:NAME ...'. `expected`: what the log must have, in this order."""
    sessions[name] = dict(files=files, keys=keys, expected=expected, seconds=seconds, never=never, clip=clip, writes=writes, folder=folder, card=card)


def damaged(data):
    data = bytearray(data)
    data[-1000] ^= 1
    return bytes(data)


def header(data, at, value):
    data = bytearray(data)
    struct.pack_into('<I', data, at, value)
    struct.pack_into('<I', data, 84, 0)
    length, = struct.unpack_from('<I', data, 8)
    struct.pack_into('<I', data, 84, zlib.crc32(data[:length]))
    return bytes(data)


STARTED = ['CPU clock 96000000', 'CPU clock 144000000', 'panel: hardware reset', 'backlight ON']      # by the program: the launcher is gone
LONG = 'Été à la mer, le grand programme de démonstration.apx'

for name, path in PROGRAMS.items():
    session(f'start {name}', {name: path.read_bytes()}, '2:SHUTTER', ['1 programs', f'starting {name}', *STARTED], 8, writes=name == 'HELLO.APX')
session('list', {n: p.read_bytes() for n, p in PROGRAMS.items()}, '2:DOWN 2.6:DOWN 3.2:M',
        [f'{len(PROGRAMS)} programs', 'starting DOOM.APX', *STARTED], 8)
session('refused', {'a damaged one.apx': damaged(HELLO), 'B.APX': header(HELLO, 24, 0x64636261), 'C.APX': LAUNCHER.read_bytes(), 'D.APX': HELLO[:50000],
                    'E.APX': HELLO, 'NOTES.TXT': b'x', '._E.APX': b'x' * 4096}, '1.2:SHUTTER 4:DOWN 4.5:DOWN 5:SHUTTER 6:DOWN 6.6:DOWN 7.2:SHUTTER',
        ['5 programs', 'starting a damaged one.apx', 'a damaged one.apx Err(Damaged)', 'starting C.APX', 'C.APX Err(KernelMemory)', 'starting E.APX', *STARTED], 11)
session('long name', {'HELLO.APX': HELLO, LONG: DEMO}, '2:DOWN 3:SHUTTER', ['2 programs', f'starting {LONG}', *STARTED, 'VPC-DEMO: start'], 9)
session('two alike', {'Program one.apx': HELLO, 'Program two.apx': DEMO}, '2:DOWN 3:SHUTTER', ['starting Program two.apx', *STARTED, 'VPC-DEMO: start'], 9)
session('autoboot short', {'DEMO.APX': DEMO, 'HELLO.APX': HELLO, 'AUTOBOOT.TXT': b'demo.apx\r\n'}, '', ['starting DEMO.APX', *STARTED], 8)
session('autoboot long', {'HELLO.APX': HELLO, LONG: DEMO, 'Autoboot.txt': b'\xef\xbb\xbf' + LONG.encode()}, '', [f'starting {LONG}', *STARTED], 8)
session('autoboot stopped', {'DEMO.APX': DEMO, 'AUTOBOOT.TXT': b'DEMO.APX'}, '2:DOWN', ['DEMO.APX Ok'], 7, never=['starting'])
session('in pieces', {'DEMO.APX': DEMO}, '2:SHUTTER', ['starting DEMO.APX', *STARTED], 8, scatter=True)
session('FAT16', {'DEMO.APX': DEMO}, '2:SHUTTER', ['starting DEMO.APX', *STARTED], 8, bits=16, spc=4, scatter=True)
session('FAT12', {'DEMO.APX': DEMO}, '', ['card Err(NoFilesystem), 0 programs'], 3, bits=12)
session('no folder', {'DEMO.APX': DEMO}, '', ['card Ok(()), 0 programs'], 3, folder='OTHER')
session('no card', None, '', ['card Err(NoCard), 0 programs'] * 2, 5)
session('clip', {'DEMO.APX': DEMO}, '2.6:DOWN:0.4 3.8:DOWN:0.4 5.6:SHUTTER:0.4 7.5:SHUTTER:0.4 13:SHUTTER:0.4',
        ['launcher: build', '1 programs', 'starting DEMO.APX', *STARTED], 19, clip=1)
session('two clips', {'DEMO.APX': DEMO}, '2.6:DOWN:0.4 3.8:DOWN:0.4 5.6:SHUTTER:0.4 8:DOWN:0.3 10:SHUTTER:0.4 16:SHUTTER:0.4',
        ['launcher: build', '1 programs', 'starting DEMO.APX', *STARTED], 22, clip=2)


def run(name):
    s = sessions[name]
    base = OUT / re.sub(r'\W+', '-', name).strip('-')
    command = [EMU, *([] if s['clip'] else [LAUNCHER]), '--root', ROOT, '--seconds', str(s['seconds']), '--shot', f"{s['seconds'] - 0.1}:{base}.png", '-v']
    image = base.with_suffix('.img')
    if s['clip']:                                         # the stock firmware does not take the cards of card_image.py
        clips = ['launcher.avi'] + ['ok.avi'] * (s['clip'] - 1)       # Play Back opens on the last one
        subprocess.run([sys.executable, ROOT / 'emu/tools/mkfat32.py', image, *(f'APPS/{n}={PROGRAMS[n]}' for n in s['files']),
                        *(f'VIDEO/MOV{n + 1:05}.AVI={OUT / clip}' for n, clip in enumerate(clips))], check=True, capture_output=True)
    elif s['files'] is not None:
        card = Card(**s['card'])
        folder = card.add(card.root, s['folder'])
        for file, data in s['files'].items():
            card.add(folder, file, data)
        card.save(image)
    if image.exists():
        command += ['--sd', image]
    for key in s['keys'].split():
        command += ['--key', key if key.count(':') == 2 else key + ':0.2']
    if s['keys']:                                         # what was on the screen just before the last key
        command += ['--shot', f"{float(s['keys'].split()[-1].split(':')[0]) - 0.1}:{base}-before.png"]
    if s['writes']:
        command += ['--wtrace', base.with_suffix('.writes')]
    log = subprocess.run(command, capture_output=True, text=True, errors='replace', check=False)
    log = log.stdout + log.stderr
    base.with_suffix('.log').write_text(log)
    image.unlink(missing_ok=True)
    problems, at = [], 0
    for text in s['expected']:
        found = log.find(text, at)
        if found < 0:
            problems.append(f'no "{text}"' + (f' after "{log[:at].splitlines()[-1]}"' if at else ''))
            break
        at = found + len(text)
    problems += [f'has "{text}"' for text in (*s['never'], 'RUST PANIC', 'unaligned access', 'unknown instruction', 'watchdog expired') if text in log]
    if 'still running' not in log:
        problems.append('did not run to the end')
    if s['writes']:
        problems += pins(base.with_suffix('.writes'))
    return problems


def pins(path):
    """The kernel's register writes that change a pin: only PA0 to PA2, the card's (tools/check_kernel.py has the list of registers)."""
    changed, count = {}, 0
    for line in open(path):
        _, pc, register, old, new = line.split()
        if KERNEL[0] <= int(pc, 16) < KERNEL[1]:
            count += 1
            changed[int(register, 16)] = changed.get(int(register, 16), 0) | int(old, 16) ^ int(new, 16)
    path.unlink()
    print(f'the kernel writes registers {count} times; pin bits changed: ' + ', '.join(f'{r:04x} {b:x}' for r, b in sorted(changed.items()) if 0x8000 <= r < 0x8800))
    return [f'register {r:04x}: bits {b:x} changed' for r, b in changed.items() if 0x8000 <= r < 0x8300 and b & ~7] or ([] if count else ['no writes seen'])


OUT.mkdir(exist_ok=True)
for old in OUT.iterdir():
    old.unlink()
video = ROOT / 're/video'
subprocess.run([sys.executable, video / 'mkcodelaunch.py', OUT / 'launcher.avi', LAUNCHER, '--on-play'], check=True, capture_output=True)
subprocess.run([sys.executable, video / 'mkavi.py', OUT, 'ok'], check=True, capture_output=True)
wanted = [n for n in sessions if not sys.argv[1:] or any(w in n for w in sys.argv[1:])]
with ThreadPoolExecutor(4) as pool:
    results = dict(zip(wanted, pool.map(run, wanted)))
for name, problems in results.items():
    print(f'{"PROBLEM" if problems else "ok"}  {name}{": " if problems else ""}{"; ".join(problems)}')
bad = sum(map(bool, results.values()))
print(f'problems: {bad or "none"}')
sys.exit(bool(bad))
