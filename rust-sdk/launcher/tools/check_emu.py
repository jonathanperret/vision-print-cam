#!/usr/bin/env python3
"""Uses the launcher in the emulator, as a person would, on cards made here; about a minute. Host only: no USB, no camera.

    python3 tools/check_emu.py [WORD...]      the sessions whose name has one of the words; default: all

Every program in Git is started from the list and must bring up the screen by itself. The emulator's card is a model made from the SDK's
driver: these runs say nothing about real cards. Output: emu-out/NAME.log, .png (the end) and
-before.png (before the last key).
"""
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[2] / 'tools')]
import program_file  # noqa: E402
from card_image import Card  # noqa: E402

ROOT, OUT = HERE.parents[2], HERE.parent / 'emu-out'
EMU, LAUNCHER = ROOT / 'emu/target/release/vpcemu', HERE.parent / 'build/launcher.elf'
PROGRAMS = {p.name: p for p in [*sorted(ROOT.glob('rust-sdk/*/build/*.elf')), ROOT / 'doom/image/doom.elf']
            if p.name != 'launcher.elf' and not p.name.endswith('-linked.elf')}
HELLO, DEMO = PROGRAMS['hello.elf'].read_bytes(), PROGRAMS['demo.elf'].read_bytes()
KERNEL = 0x023f2000, 0x023f8000
sessions = {}


def session(name, files, keys, expected, seconds, never=(), clip=False, writes=False, folder='APPS', flags=False, **card):
    """`files`: name -> contents. `keys`: 'TIME:NAME ...'. `expected`: what the log must have, in this order."""
    sessions[name] = dict(files=files, keys=keys, expected=expected, seconds=seconds, never=never, clip=clip, writes=writes, folder=folder, flags=flags, card=card)


def damaged(data):
    data = bytearray(data)
    data[-1000] ^= 1
    return bytes(data)


def other_board(data):
    pieces = [(a, c, m, 7) for a, c, m in program_file.parse(data)[3]]
    return program_file.build(program_file.parse(data)[2], 1, pieces, 'test', 'silvergear')


LINKED = b'\x7fELF' + DEMO[4:16] + DEMO[16:28] + bytes(400)       # as the linker's: an ELF file for the camera without our note
STARTED = ['CPU clock 96000000', 'CPU clock 144000000', 'panel: hardware reset', 'backlight ON']      # by the program: the launcher is gone
DEMO_STARTED = STARTED[:-1] + ['VPC-DEMO: start', STARTED[-1]]   # it speaks before its first picture lights the screen
LONG = 'Été à la mer, le grand programme de démonstration.elf'

for name, path in PROGRAMS.items():
    session(f'start {name}', {name: path.read_bytes()}, '2:SHUTTER', ['1 programs', f'starting {name}', *STARTED], 8, writes=name == 'hello.elf')
session('list', {n: p.read_bytes() for n, p in PROGRAMS.items()}, '1.6:DOWN 2:DOWN 2.6:DOWN 3.2:M',
        [f'{len(PROGRAMS)} programs', 'starting doom.elf', *STARTED], 8)
session('refused', {'a damaged one.elf': damaged(HELLO), 'b.elf': other_board(HELLO), 'c.elf': LAUNCHER.read_bytes(), 'd.elf': HELLO[:50000], 'e.elf': LINKED,
                    'f.elf': b'something else', 'g.elf': HELLO, 'NOTES.TXT': b'x', '._g.elf': b'x' * 4096}, '1.2:SHUTTER 4:DOWN 4.5:DOWN 5:SHUTTER 9:UP 9.5:UP 10:UP 11:SHUTTER',
        ['7 programs', 'starting a damaged one.elf', 'a damaged one.elf Err(Damaged)', 'starting c.elf', 'c.elf Err(KernelMemory)', 'starting g.elf', *STARTED], 15)
session('refused, reasons', {'b.elf': other_board(HELLO), 'd.elf': HELLO[:50000], 'e.elf': LINKED, 'f.elf': b'something else'}, '',
        ['4 programs', 'b.elf Err(OtherBoard)', 'd.elf Err(Damaged)', 'e.elf Err(NotOurs)', 'f.elf Err(Format)'], 5)
# Names: ours are in small letters, any others are as good. An 8.3 name in capitals is a short entry alone.
session('capitals', {'DEMO.ELF': DEMO}, '2:SHUTTER', ['1 programs', 'starting DEMO.ELF', *DEMO_STARTED], 8, folder='APPS')
session('small letters, noted by flags', {'demo.elf': DEMO}, '2:SHUTTER', ['1 programs', 'starting demo.elf', *DEMO_STARTED], 8, folder='apps', flags=True)
session('mixed letters', {'Mixed Case Demo.Elf': DEMO}, '2:SHUTTER', ['1 programs', 'starting Mixed Case Demo.Elf', *DEMO_STARTED], 8, folder='Apps')
session('autoboot in other letters', {'demo.elf': DEMO, 'hello.elf': HELLO, 'autoboot.txt': b'Demo.ELF\n'}, '', ['starting demo.elf', *DEMO_STARTED], 8, folder='apps')
session('autoboot of capitals', {'DEMO.ELF': DEMO, 'HELLO.ELF': HELLO, 'AutoBoot.Txt': b'demo.elf'}, '', ['starting DEMO.ELF', *DEMO_STARTED], 8)
session('long name', {'hello.elf': HELLO, LONG: DEMO}, '2:DOWN 3:SHUTTER', ['2 programs', f'starting {LONG}', *DEMO_STARTED], 9)
session('two alike', {'Program one.elf': HELLO, 'Program two.elf': DEMO}, '2:DOWN 3:SHUTTER', ['starting Program two.elf', *DEMO_STARTED], 9)
session('autoboot short', {'demo.elf': DEMO, 'hello.elf': HELLO, 'AUTOBOOT.TXT': b'demo.elf\r\n'}, '', ['starting demo.elf', *STARTED], 8)
session('autoboot long', {'hello.elf': HELLO, LONG: DEMO, 'Autoboot.txt': b'\xef\xbb\xbf' + LONG.encode()}, '', [f'starting {LONG}', *STARTED], 8)
session('autoboot stopped', {'demo.elf': DEMO, 'AUTOBOOT.TXT': b'demo.elf'}, '2:DOWN', ['demo.elf Ok'], 7, never=['starting'])
session('in pieces', {'demo.elf': DEMO}, '2:SHUTTER', ['starting demo.elf', *STARTED], 8, scatter=True)
session('FAT16', {'demo.elf': DEMO}, '2:SHUTTER', ['starting demo.elf', *STARTED], 8, bits=16, spc=4, scatter=True)
session('FAT12', {'demo.elf': DEMO}, '', ['card Err(NoFilesystem), 0 programs'], 3, bits=12)
session('no folder', {'demo.elf': DEMO}, '', ['card Ok(()), 0 programs'], 3, folder='OTHER')
session('no card', None, '', ['card Err(NoCard), 0 programs'] * 2, 5)
session('clip', {'demo.elf': DEMO}, '2.6:DOWN:0.4 3.8:DOWN:0.4 5.6:SHUTTER:0.4 7.5:SHUTTER:0.4 13:SHUTTER:0.4',
        ['launcher: build', '1 programs', 'starting demo.elf', *STARTED], 19, clip=1)
session('two clips', {'demo.elf': DEMO}, '2.6:DOWN:0.4 3.8:DOWN:0.4 5.6:SHUTTER:0.4 8:DOWN:0.3 10:SHUTTER:0.4 16:SHUTTER:0.4',
        ['launcher: build', '1 programs', 'starting demo.elf', *STARTED], 22, clip=2)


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
        folder = card.add(card.root, s['folder'], flags=s['flags'])
        for file, data in s['files'].items():
            card.add(folder, file, data, s['flags'])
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
