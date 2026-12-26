#!/usr/bin/env python3
"""Uses the launcher in the emulator, as a person would, on cards made here; about two minutes. Host only: no USB, no camera.

    python3 tools/check_emu.py [WORD...]      the sessions whose name has one of the words; default: all
    SHARE=1/3 python3 tools/check_emu.py      a third of them, as tools/share.sh divides

Programs are started from the list, must bring up the screen by themselves, and are left with POWER: the list must come back, on the same
program, and start another. What starts a program and what leaves it is the same code in all of ours, so not each is tried: one of the library's,
one without the library, the one in C, and six in a row. The screen must never be lit with an old picture on it. The emulator's card is a model made from the SDK's
driver: these runs say nothing about real cards. Output: emu-out/NAME.log, .png (the end) and
-before.png (before the last key).
"""
import os
import random
import re
import struct
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[2] / 'tools')]
import program_file  # noqa: E402
from PIL import Image  # noqa: E402
from card_image import Card  # noqa: E402

ROOT, OUT = HERE.parents[2], HERE.parent / 'emu-out'
EMU, LAUNCHER = ROOT / 'emu/target/release/vpcemu', HERE.parent / 'build/launcher.elf'
# All but the launcher, and the tests' media, whose way out is to turn the camera off.
PROGRAMS = {p.name: p for p in [*sorted(ROOT.glob('rust-sdk/*/build/*.elf')), ROOT / 'doom/image/build/doom.elf']
            if p.name not in ('launcher.elf', 'media.elf', 'romprobe.elf') and not p.name.endswith('-linked.elf')
            and not p.parts[-3].startswith('flash')}        # what is for the flash is not in Git, and not started from a list
# Those with a picture for the list: a program (compositor) without a thumbnail.png in its folder has none.
PICTURES = sum((p.parent / 'thumbnail.png').exists() or (p.parents[1] / 'thumbnail.png').exists() for p in PROGRAMS.values())
HELLO, DEMO = PROGRAMS['hello.elf'].read_bytes(), PROGRAMS['demo.elf'].read_bytes()
MENU, STACK, KERNEL = 0x023b3000, 0x023e9000, (0x023f9000, 0x02400000)
sessions = {}


def session(name, files, keys, expected, seconds, never=(), clip=False, writes=False, folder='APPS', flags=False, launcher={}, options='', off=False,
            direct=None, gauge=None, then=(), **card):
    """`files`: name -> contents. `keys`: 'TIME:NAME ...'. `expected`: what the log must have, in this order. `launcher`: the launcher's own file.
    `options`: more for the emulator. `off`: the camera must turn off at the end. `direct`: a program to start in place of the launcher.
    `gauge`: a time at which POWER has been held for 1 s: the screen must show it (apx/src/hold.rs). `then`: what the log must have after all of
    `expected`, in any order."""
    sessions[name] = dict(files=files, keys=keys, expected=expected, seconds=seconds, never=never, clip=clip, writes=writes, folder=folder, flags=flags,
                          launcher={'launcher.elf': LAUNCHER.read_bytes()} if launcher == {} else launcher, options=options, off=off, direct=direct, gauge=gauge, then=then, card=card)


def damaged(data, at=-1000):
    data = bytearray(data)
    data[at] ^= 1
    return bytes(data)


def other_board(data):
    pieces = [(a, c, m, 7) for a, c, m in program_file.parse(data)[3]]
    return program_file.build(program_file.parse(data)[2], 1, pieces, 'test', 'silvergear')


LINKED = b'\x7fELF' + DEMO[4:16] + DEMO[16:28] + bytes(400)       # as the linker's: an ELF file for the camera without our note
STARTED = ['CPU clock 96000000', 'CPU clock 144000000', 'panel: hardware reset', 'backlight ON']      # by the program: the launcher is gone
DEMO_STARTED = STARTED[:-1] + ['VPC-DEMO: start', STARTED[-1]]   # it speaks before its first picture lights the screen
LONG = 'Été à la mer, le grand programme de démonstration.elf'

# The kernel, then the launcher again, which knows where it was.
BACK = ['back to the launcher', 'CPU clock 96000000', 'CPU clock 144000000', 'launcher: build', 'launcher: back from a program', 'backlight ON']
OFF = 'main power domain released'
SENSORS = '--timer3 --te-ms 16.7 --sensors --dvp --adc1 812 --paper-sensor present'

NO_GAUGE = 'hello.elf',                                             # it does not use our library
for name in 'demo.elf', 'hello.elf', 'doom.elf':
    session(f'start {name}, back', {'a first.elf': HELLO, name: PROGRAMS[name].read_bytes(), 'z last.elf': DEMO}, '2:DOWN 2.6:SHUTTER 11:POWER:3.5 17:DOWN 17.6:SHUTTER',
            ['3 programs', f'starting {name}', *STARTED, *BACK, 'starting z last.elf', *DEMO_STARTED], 23, options=SENSORS,
            writes=name == 'hello.elf', gauge=None if name in NO_GAUGE else 12)
session('list', {n: p.read_bytes() for n, p in PROGRAMS.items()}, ' '.join(f'{1.6 + 0.4 * n:.1f}:DOWN' for n in range(sorted(PROGRAMS).index('doom.elf'))) + ' 3.8:M',
        [f'{len(PROGRAMS)} programs', f'launcher: {PICTURES} pictures', 'starting doom.elf', *STARTED], 8)
session('refused', {'a damaged one.elf': damaged(HELLO), 'b.elf': other_board(HELLO), 'c.elf': LAUNCHER.read_bytes(), 'd.elf': HELLO[:50000], 'e.elf': LINKED,
                    'f.elf': b'something else', 'g.elf': HELLO, 'NOTES.TXT': b'x', '._g.elf': b'x' * 4096}, '1.2:SHUTTER 4:DOWN 4.5:DOWN 5:SHUTTER 9:UP 9.5:UP 10:UP 11:SHUTTER',
        ['7 programs', 'starting a damaged one.elf', 'a damaged one.elf Err(Damaged)', 'starting c.elf', 'c.elf Err(KernelMemory)', 'starting g.elf', *STARTED], 15)
session('refused, reasons', {'b.elf': other_board(HELLO), 'd.elf': HELLO[:50000], 'e.elf': LINKED, 'f.elf': b'something else'}, '',
        ['4 programs', 'b.elf Err(OtherBoard)', 'd.elf Err(Damaged)', 'e.elf Err(NotOurs)', 'f.elf Err(Format)'], 5)
# Pictures: a table of sections that leads anywhere must not hurt the list (nothing has been checked yet when it is read). Of these files only
# one still leads to its picture, that with too high a count.
def table_at(data, *words):
    """`words`: (offset, format, value). The checksum is left wrong: the file will be refused, but only later."""
    data = bytearray(data)
    for at, form, value in words:
        struct.pack_into(form, data, at, value)
    return bytes(data)


TABLE = struct.unpack_from('<I', DEMO, 32)[0]
WILD = {f'wild {n:02}.elf': table_at(DEMO, *words) for n, words in enumerate([
    *([(32, '<I', at)] for at in (0, 1, 11000, 11263, 11264, 0x7fffffff, 0xffffffff)), [(48, '<H', 0xffff)], [(48, '<H', 0)], [(50, '<H', 0xffff)], [(46, '<H', 0)],
    *([(TABLE + 40 + field, '<I', value)] for field in (0, 16, 20) for value in (0x7fffffff, 0xffffffff, 0xffffd800)),
    *([(TABLE + 80 + 16, '<I', value)] for value in (11263, 0xffffffff))])}
session('pictures', {'demo.elf': DEMO, 'without.elf': program_file.build(program_file.parse(DEMO)[2], 1, [(*p, 7) for p in program_file.parse(DEMO)[3]], 'test'),
                     'short.elf': DEMO[:9000], **WILD}, '3:UP 4:DOWN 5:SHUTTER', [f'{len(WILD) + 3} programs', 'launcher: 2 pictures', 'demo.elf Ok', *DEMO_STARTED], 12)
session('more programs than pictures', {f'p{n:02}.elf': HELLO if n % 2 else DEMO for n in range(40)}, '3:UP 5:SHUTTER', ['40 programs', 'launcher: 32 pictures', 'starting p39.elf', *STARTED], 11)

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
session('clip', {'demo.elf': DEMO}, '4.6:DOWN:0.4 5.8:DOWN:0.4 7.6:SHUTTER:0.4 9.5:SHUTTER:0.4 15:SHUTTER:0.4',
        ['launcher: build', '1 programs', 'starting demo.elf', *STARTED], 21, clip=1)
session('two clips', {'demo.elf': DEMO}, '4.6:DOWN:0.4 5.8:DOWN:0.4 7.6:SHUTTER:0.4 10:DOWN:0.3 12:SHUTTER:0.4 18:SHUTTER:0.4',
        ['launcher: build', '1 programs', 'starting demo.elf', *STARTED], 24, clip=2)

# Back to the launcher.
def launcher_with(kernel=lambda c: c, menu=lambda c: c):
    _, build, entry, pieces = program_file.parse(LAUNCHER.read_bytes())
    changed = [(a, bytes((kernel if a == KERNEL[0] else menu)(bytearray(c))), m) for a, c, m in pieces]
    return program_file.build(entry, 1, [(a, c, max(m, len(c)), 7) for a, c, m in changed], build)


def filling_the_ram():
    """hello, with noise in all the RAM it does not use, up to the stack."""
    noise, at, pieces = random.Random(1), 0x02000000, []
    for address, contents, memory in [*program_file.parse(HELLO)[3], (STACK, b'', 0)]:
        if address > at:
            pieces.append((at, noise.randbytes(address - at), address - at, 7))
        if memory:
            pieces.append((address, contents, memory, 7))
        at = address + memory
    return program_file.build(program_file.parse(HELLO)[2], 1, pieces, 'test')


GO = '2:SHUTTER 6:POWER:3.5'
SOME = {'demo.elf': DEMO, 'hello.elf': HELLO}
starts = lambda name: [f'starting {name}', *STARTED]
order = ['demo.elf', 'drive.elf', 'hello.elf', 'keys.elf', 'pd1000.elf', 'windup.elf']           # as listed
session('rounds', {n: PROGRAMS[n].read_bytes() for n in order},
        ' '.join(('' if n == 0 else f'{2 + 10 * n}:DOWN ') + f'{2.6 + 10 * n:.1f}:SHUTTER {7 + 10 * n}:POWER:3.2' for n in range(6)) + ' 62:UP:0.2 62.6:SHUTTER',
        [t for n in order for t in [*starts(n), *BACK]] + starts('pd1000.elf'), 68, options=SENSORS)
session('photo and print, then back', {'devices.elf': PROGRAMS['devices.elf'].read_bytes(), 'pd1000.elf': PROGRAMS['pd1000.elf'].read_bytes()},
        '2:SHUTTER 9:SHUTTER 16:PRINT 32:POWER:3.8 38:DOWN 39:SHUTTER', [*starts('devices.elf'), 'saved', 'job Ok', *BACK, *starts('pd1000.elf')[:-1]], 45, options=SENSORS,
        then=[starts('pd1000.elf')[-1], 'sensor 0: first frame'])      # the first picture lit and the sensor's first frame, whichever comes first
session('autoboot, once', {**SOME, 'AUTOBOOT.TXT': b'hello.elf'}, '8:POWER:3.5 16:UP 17:SHUTTER', [*starts('hello.elf'), *BACK, 'hello.elf Ok', *starts('demo.elf')], 22)
session('filling the RAM', {'full.elf': filling_the_ram(), 'hello.elf': HELLO}, '6:SHUTTER 14:POWER:3.5 21:DOWN 22:SHUTTER', [*starts('full.elf'), *BACK, *starts('hello.elf')], 27)
for name, file, folder in ('capitals', 'LAUNCHER.ELF', 'APPS'), ('small letters', 'launcher.elf', 'apps'), ('mixed letters', 'Launcher.Elf', 'Apps'):
    session(f'back, {name}', SOME, GO, ['2 programs', *starts('demo.elf'), *BACK], 13, folder=folder, launcher={file: LAUNCHER.read_bytes()}, scatter=True)
session('back, another menu with the same kernel', SOME, GO, [*starts('demo.elf'), *BACK], 13, launcher={'launcher.elf': launcher_with(menu=lambda c: c + b'more')})
session('back, FAT16', SOME, GO, [*starts('demo.elf'), *BACK], 13, bits=16, spc=4)
for name, file in ('without its file', None), ('damaged', damaged(LAUNCHER.read_bytes(), 50000)), ('cut short', LAUNCHER.read_bytes()[:99999]), \
        ('with another kernel', launcher_with(kernel=lambda c: damaged(c, 9000))), ('a program in its place', HELLO):
    session(f'launcher {name}: off', SOME, GO, [*starts('demo.elf'), *BACK[:2], OFF], 16, launcher=file and {'launcher.elf': file}, never=['back from a program'], off=True)
session('card taken out: off', SOME, GO, [*starts('demo.elf'), 'the card is out', BACK[1], OFF], 20, options='--sd-eject 5', never=['back from a program'], off=True)
for name, at in ('code', 0x023fa000), ('first words', KERNEL[0] + 12), ('constants', None):
    session(f'kernel damaged, {name}: off', SOME, GO, [*starts('demo.elf'), 'apx: power off', OFF], 16, options=f'--ram-at 5:{at or 0x023fe000:x}:{OUT}/four-bytes',
            never=['back to the launcher'], off=True)
for name in 'demo.elf', 'hello.elf', 'doom.elf':
    session(f'{name} without the launcher: off', SOME, '8:POWER:3.5', [*STARTED[1:], OFF], 16, never=['back to the launcher'], direct=PROGRAMS[name], off=True)
session('clip, back', SOME, '4.6:DOWN:0.4 5.8:DOWN:0.4 7.6:SHUTTER:0.4 9.5:SHUTTER:0.4 15:SHUTTER:0.4 20:POWER:3.5 26:DOWN 27:SHUTTER',
        ['launcher: build', '2 programs', *starts('demo.elf'), *BACK, *starts('hello.elf')], 32, clip=1)


def run(name):
    s = sessions[name]
    base = OUT / re.sub(r'\W+', '-', name).strip('-')
    command = [EMU, *([] if s['clip'] else [s['direct'] or LAUNCHER]), '--root', ROOT, '--seconds', str(s['seconds']), '--shot', f"{s['seconds'] - 0.1}:{base}.png", '-v']
    command += s['options'].split()
    image = base.with_suffix('.img')
    if s['clip']:                                         # the stock firmware does not take the cards of card_image.py
        clips = ['launcher.avi'] + ['ok.avi'] * (s['clip'] - 1)       # Play Back opens on the last one
        subprocess.run([sys.executable, ROOT / 'emu/tools/mkfat32.py', image, *(f'APPS/{n}={PROGRAMS[n]}' for n in s['files']), f'APPS/launcher.elf={LAUNCHER}',
                        *(f'VIDEO/MOV{n + 1:05}.AVI={OUT / clip}' for n, clip in enumerate(clips))], check=True, capture_output=True)
    elif s['files'] is not None:
        card = Card(**s['card'])
        folder = card.add(card.root, s['folder'], flags=s['flags'])
        for file, data in {**(s['launcher'] or {}), **s['files']}.items():
            card.add(folder, file, data, s['flags'])
        card.save(image)
    if image.exists():
        command += ['--sd', image]
    for key in s['keys'].split():
        command += ['--key', key if key.count(':') == 2 else key + ':0.2']
    keys = [(float(at), name) for at, name, *_ in (key.split(':') for key in s['keys'].split())]
    for (at, name), (then, left) in zip(keys, keys[1:]):  # a program that has started and waits to be left
        if name == 'SHUTTER' and left == 'POWER' and then - at > 3:
            command += ['--skip', f'{at + 2.5}:{then - 0.1}']
    if s['keys']:                                         # what was on the screen just before the last key
        command += ['--shot', f"{float(s['keys'].split()[-1].split(':')[0]) - 0.1}:{base}-before.png"]
    if s['gauge']:
        command += ['--shot', f"{s['gauge']}:{base}-gauge.png"]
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
    if not problems:
        problems += [f'no "{text}" after "{log[:at].splitlines()[-1]}"' for text in s['then'] if log.find(text, at) < 0]
    problems += [f'has "{text}"' for text in (*s['never'], 'RUST PANIC', 'unaligned access', 'unknown instruction', 'watchdog expired', 'lit with an old picture', 'reset with the backlight on') if text in log]
    if ('power-off sequence sent' if s['off'] else 'still running') not in log:
        problems.append('did not run to the end')
    if s['gauge']:
        problems += gauge(f'{base}-gauge.png')
    if s['writes']:
        problems += usb(base.with_suffix('.writes')) + pins(base.with_suffix('.writes'))
    return problems


def gauge(path):
    """The POWER gauge: its white edge all round, and the bar about half full."""
    screen = Image.open(path).convert('L')
    edge = [screen.getpixel(p) for x in range(88, 232) for p in ((x, 104), (x, 135))] + [screen.getpixel(p) for y in range(104, 136) for p in ((88, y), (231, y))]
    if min(edge) < 200:
        return ['no gauge while POWER is held']
    full = sum(screen.getpixel((x, 120)) > 200 for x in range(124, 220))
    return [] if 34 <= full <= 54 else [f'the gauge is at {full} of 96, not 48']


def usb(path):
    """The launcher sets the USB controller up in the same way each time (the emulator has no computer at the other end)."""
    starts, last = [], None
    for line in open(path):
        time, pc, register, _, new = line.split()
        if MENU <= int(pc, 16) < KERNEL[0]:
            if last is None or float(time) - last > 3:                   # another program has run in between
                starts.append([])
            last = float(time)
            if 0xa000 <= int(register, 16) < 0xa100 or 0xd800 <= int(register, 16) < 0xd900:
                starts[-1].append((register, new))
    same = len(starts) == 2 and len(starts[0]) > 10 and starts[0][2:] == starts[1][2:]         # the first two keep some of what was there
    return [] if same else [f'the USB set-up differs: {starts}']


def pins(path):
    """The kernel's register writes that change a pin: only PA0 to PA2, the card's (tools/vpc/src/check.rs has the list of registers)."""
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
(OUT / 'four-bytes').write_bytes(b'\x55\xaa\x55\xaa')
subprocess.run([sys.executable, ROOT / 'tools/mkcodelaunch.py', OUT / 'launcher.avi', LAUNCHER, '--on-play'], check=True, capture_output=True)
subprocess.run([sys.executable, ROOT / 'tools/mkavi.py', OUT, 'ok'], check=True, capture_output=True)
wanted = [n for n in sessions if not sys.argv[1:] or any(w in n for w in sys.argv[1:])]
part, parts = map(int, os.environ.get('SHARE', '1/1').split('/'))
assert 1 <= part <= parts
shares = [[] for _ in range(parts)]
for name in sorted(wanted, key=lambda n: -sessions[n]['seconds']):                    # the longest first, each to the share with the least so far
    min(shares, key=lambda share: sum(sessions[n]['seconds'] for n in share)).append(name)
assert sorted(n for share in shares for n in share) == sorted(wanted)
wanted = shares[part - 1]
with ThreadPoolExecutor(4) as pool:
    results = dict(zip(wanted, pool.map(run, wanted)))
for name, problems in results.items():
    print(f'{"PROBLEM" if problems else "ok"}  {name}{": " if problems else ""}{"; ".join(problems)}')
bad = sum(map(bool, results.values()))
print(f'problems: {bad or "none"}')
sys.exit(bool(bad))
