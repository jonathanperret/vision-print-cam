#!/usr/bin/env python3
"""Starts programs from the camera application's Applications page in the emulator, as a person would, on cards made here; about two minutes. Host only: no USB, no camera.

    python3 tools/check_emu.py [WORD...]      the sessions whose name has one of the words; default: all
    SHARE=1/3 python3 tools/check_emu.py      a third of them, as tools/share.sh divides

Programs are started from the list, must bring up the screen by themselves, and are left with POWER: the application must come back and start another.
What starts a program and what leaves it is the same code in all of ours, so not each is tried: one of the library's,
one without the library, the one in C, and three in a row. The screen must never be lit with an old picture on it. The emulator's card is a model:
these runs say nothing about real cards. Output: emu-out/NAME.log, .png (the end) and -before.png (before the last key).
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
from card_image import Card  # noqa: E402

ROOT, OUT = HERE.parents[2], HERE.parent / 'emu-out'
EMU, CAMERA = ROOT / 'emu/target/release/vpcemu', ROOT / 'rust-sdk/camera-app/build/camera.elf'
# Enough of ours to start, among them one without the library and one in C.
PROGRAMS = {p.name: p for p in [*sorted(ROOT.glob('rust-sdk/*/build/*.elf')), ROOT / 'doom/image/build/doom.elf']
            if p.name in ('demo.elf', 'devices.elf', 'doom.elf', 'hello.elf', 'pd1000.elf')}
HELLO, DEMO = PROGRAMS['hello.elf'].read_bytes(), PROGRAMS['demo.elf'].read_bytes()
STACK, KERNEL = 0x023e9000, (0x023f9000, 0x02400000)
sessions = {}


def session(name, files, keys, expected, seconds, never=(), clip=0, writes=False, camera={}, options='', off=False, restart=False,
            direct=None, then=(), page=True, **card):
    """`files`: name -> contents. `keys`: 'TIME:NAME ...'; before them, with `page`, those that open the Applications page, which is up at 5 s.
    `expected`: what the log must have, in this order. `camera`: the application's own file on the card. `options`: more for the emulator. `off`: the camera must turn off at the
    end. `restart`: it must start again, with what the flash holds: the stock firmware. `direct`: a program to start in place of the application. `clip`: from the stock firmware
    and the clip, with so many films on the card. `then`: what the log must have after all of `expected`, in any order."""
    if page and not direct and not clip:
        keys = '3:DOWN:0.1 3.4:DOWN:0.1 3.8:DOWN:0.1 4.3:SHUTTER ' + keys
    sessions[name] = dict(files=files, keys=keys, expected=expected, seconds=seconds, never=never, clip=clip, writes=writes,
                          camera={'camera.elf': CAMERA.read_bytes()} if camera == {} else camera, options=options, off=off, restart=restart, direct=direct, then=then, card=card)


def damaged(data, at=-1000):
    data = bytearray(data)
    data[at] ^= 1
    return bytes(data)


def other_board(data):
    pieces = [(a, c, m, 7) for a, c, m in program_file.parse(data)[3]]
    return program_file.build(program_file.parse(data)[2], 1, pieces, 'test', 'silvergear')


LINKED = b'\x7fELF' + DEMO[4:16] + DEMO[16:28] + bytes(400)       # as the linker's: an ELF file for the camera without our note
STARTED = ['CPU clock 96000000', 'CPU clock 144000000', 'panel: hardware reset', 'backlight ON']      # by the program: the application is gone
DEMO_STARTED = STARTED[:-1] + ['VPC-DEMO: start', STARTED[-1]]   # it speaks before its first picture lights the screen
LONG = 'Été à la mer, le grand programme de démonstration.elf'

# The kernel, then the application again: its menu, Applications chosen. SHUTTER opens the page.
BACK = ['back to the camera application', 'CPU clock 96000000', 'CPU clock 144000000', 'camera: build', 'camera: battery']
RESTART = ['back to the camera application', 'restarting from the flash', 'PSRM:']
OFF = 'main power domain released'
SENSORS = '--timer3 --te-ms 16.7 --sensors --dvp --adc1 812 --paper-sensor present'

for name in 'hello.elf', 'doom.elf':
    session(f'start {name}, back', {'a first.elf': HELLO, name: PROGRAMS[name].read_bytes(), 'z last.elf': DEMO}, '5.4:DOWN 6:SHUTTER 14:POWER:2.5 20:SHUTTER 21:DOWN 21.5:DOWN 22:SHUTTER',
            ['3 applications', f'starting {name}', *STARTED, *BACK, 'starting z last.elf', *DEMO_STARTED], 27, options=SENSORS, writes=name == 'hello.elf')
session('refused', {'a damaged one.elf': damaged(HELLO), 'b.elf': other_board(HELLO), 'd.elf': HELLO[:50000], 'e.elf': LINKED,
                    'f.elf': b'something else', 'g.elf': HELLO, 'NOTES.TXT': b'x', '._g.elf': b'x' * 4096},
        ' '.join(f'{6 + 2 * n}:SHUTTER {7 + 2 * n}:DOWN' for n in range(5)) + ' 16:SHUTTER',
        ['6 applications', 'a damaged one.elf not started: Damaged', 'b.elf not started: OtherBoard', 'd.elf not started: Damaged', 'e.elf not started: NotOurs', 'f.elf not started: Format',
         'starting g.elf', *STARTED], 20)
# Pictures: a table of sections that leads anywhere must not hurt the page (nothing has been checked yet when it is read).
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
                     'short.elf': DEMO[:9000], **WILD}, ' '.join(f'{5.5 + 0.4 * n:.1f}:DOWN:0.1' for n in range(len(WILD) + 3)) + f' {6.5 + 0.4 * (len(WILD) + 3):.1f}:SHUTTER',
        [f'{len(WILD) + 3} applications', 'starting demo.elf', *DEMO_STARTED], 21)
session('many programs', {f'p{n:02}.elf': HELLO if n % 2 else DEMO for n in range(40)}, '6:UP 8:SHUTTER', ['40 applications', 'starting p39.elf', *STARTED], 14)

# The names, the volumes' kinds and files in pieces are tested in ../../fat/tests and check_fat.py; here, that what the page lists is what is started.
session('long name', {'hello.elf': HELLO, LONG: DEMO}, '6:DOWN 7:SHUTTER', [f'starting {LONG}', *STARTED], 13)
session('capitals', {'DEMO.ELF': DEMO, 'HELLO.ELF': HELLO}, '6:SHUTTER', ['starting DEMO.ELF', *DEMO_STARTED], 12, folder='apps')
session('FAT12', {'demo.elf': DEMO}, '6:SHUTTER', ['demo.elf not started: NoFilesystem'], 9, bits=12)
session('two clips', {'demo.elf': DEMO}, '4.6:DOWN:0.4 5.8:DOWN:0.4 7.6:SHUTTER:0.4 10:DOWN:0.3 12:SHUTTER:0.4', ['camera: build', '1 applications'], 17, clip=2)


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


GO = '6:SHUTTER 11:POWER:2.5'
SOME = {'demo.elf': DEMO, 'hello.elf': HELLO}
starts = lambda name: [f'starting {name}', *STARTED]
order = ['demo.elf', 'hello.elf', 'pd1000.elf']           # as listed
session('rounds', {n: PROGRAMS[n].read_bytes() for n in order},
        ' '.join(' '.join(f'{5.2 + 13 * n + 0.4 * k:.1f}:DOWN:0.1' for k in range(n)) + f' {6.4 + 13 * n:.1f}:SHUTTER {11.5 + 13 * n}:POWER:2.5 {17 + 13 * n}:SHUTTER' for n in range(3)) + ' 45:SHUTTER',
        [t for n in order for t in [*starts(n), *BACK]] + starts('demo.elf'), 50, options=SENSORS)
session('photo and print, then back', {'devices.elf': PROGRAMS['devices.elf'].read_bytes(), 'pd1000.elf': PROGRAMS['pd1000.elf'].read_bytes()},
        '6:SHUTTER 13:SHUTTER 18:PRINT 22.5:POWER:3 29:SHUTTER 30:DOWN 31:SHUTTER', [*starts('devices.elf'), 'saved', 'job Err(NoPaper)', *BACK, *starts('pd1000.elf')[:-1]], 38, options=SENSORS.replace('present', 'out:21.5'),
        then=[starts('pd1000.elf')[-1], 'sensor 0: first frame'])      # the first picture lit and the sensor's first frame, whichever comes first
session('filling the RAM', {'full.elf': filling_the_ram(), 'hello.elf': HELLO}, '6:SHUTTER 18:POWER:2.5 25:SHUTTER 26:DOWN 27:SHUTTER', [*starts('full.elf'), *BACK, *starts('hello.elf')], 32)
session('back, capitals, in pieces', SOME, GO, ['2 applications', *starts('demo.elf'), *BACK], 18, camera={'CAMERA.ELF': CAMERA.read_bytes()}, scatter=True)
session('back, FAT16', SOME, GO, [*starts('demo.elf'), *BACK], 18, bits=16, spc=4, scatter=True)
for name, file in ('damaged', damaged(CAMERA.read_bytes(), 50000)), ('cut short', CAMERA.read_bytes()[:99999]):
    session(f'camera.elf {name}: restart', SOME, GO, [*starts('demo.elf'), *RESTART], 18, camera={'camera.elf': file}, restart=True)
session('card taken out: restart', SOME, GO, [*starts('demo.elf'), RESTART[0], 'the card is out', *RESTART[1:]], 22, options='--sd-eject 9', restart=True)
for name, at in ('code', 0x023fa000), ('first words', KERNEL[0] + 12):
    session(f'kernel damaged, {name}: off', SOME, GO, [*starts('demo.elf'), 'apx: power off', OFF], 18, options=f'--ram-at 9:{at:x}:{OUT}/four-bytes',
            never=['back to the camera application'], off=True)
for name in 'demo.elf', 'hello.elf':
    session(f'{name} without the kernel: off', SOME, '8:POWER:3.5', [*STARTED[1:], OFF], 16, never=['back to the camera application'], direct=PROGRAMS[name], off=True)
session('clip, back', SOME, '4.6:DOWN:0.4 5.8:DOWN:0.4 7.6:SHUTTER:0.4 9.5:SHUTTER:0.4 13:DOWN:0.1 13.4:DOWN:0.1 13.8:DOWN:0.1 14.3:SHUTTER 16:SHUTTER 21:POWER:2.5 27:SHUTTER 28:DOWN 29:SHUTTER',
        ['camera: build', '2 applications', *starts('demo.elf'), *BACK, *starts('hello.elf')], 34, clip=1)


def run(name):
    s = sessions[name]
    base = OUT / re.sub(r'\W+', '-', name).strip('-')
    command = [EMU, *([] if s['clip'] else [s['direct'] or CAMERA]), '--root', ROOT, '--seconds', str(s['seconds']), '--shot', f"{s['seconds'] - 0.1}:{base}.png", '-v']
    command += s['options'].split()
    image = base.with_suffix('.img')
    if s['clip']:                                         # the stock firmware does not take the cards of card_image.py
        clips = ['camera.avi'] + ['ok.avi'] * (s['clip'] - 1)       # Play Back opens on the last one
        subprocess.run([sys.executable, ROOT / 'emu/tools/mkfat32.py', image, *(f'APPS/{n}={PROGRAMS[n]}' for n in s['files']), f'APPS/camera.elf={CAMERA}',
                        *(f'VIDEO/MOV{n + 1:05}.AVI={OUT / clip}' for n, clip in enumerate(clips))], check=True, capture_output=True)
    elif s['files'] is not None:
        card = Card(**{k: v for k, v in s['card'].items() if k != 'folder'})
        folder = card.add(card.root, s['card'].get('folder', 'APPS'))
        for file, data in {**s['camera'], **s['files']}.items():
            card.add(folder, file, data)
        card.save(image)
    if image.exists():
        command += ['--sd', image]
    for key in s['keys'].split():
        command += ['--key', key if key.count(':') == 2 else key + ':0.2']
    if s['restart']:
        command += ['--restart']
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
    if not problems:
        problems += [f'no "{text}" after "{log[:at].splitlines()[-1]}"' for text in s['then'] if log.find(text, at) < 0]
    problems += [f'has "{text}"' for text in (*s['never'], 'RUST PANIC', 'unaligned access', 'unknown instruction', 'watchdog expired', 'lit with an old picture', 'reset with the backlight on') if text in log]
    if ('power-off sequence sent' if s['off'] else 'still running') not in log:
        problems.append('did not run to the end')
    if s['writes']:
        problems += pins(base.with_suffix('.writes'))
    return problems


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
subprocess.run([sys.executable, ROOT / 'tools/mkcodelaunch.py', OUT / 'camera.avi', CAMERA, '--on-play'], check=True, capture_output=True)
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
