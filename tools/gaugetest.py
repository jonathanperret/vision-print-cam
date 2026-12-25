#!/usr/bin/env python3
"""Tries the POWER gauge (rust-sdk/apx/src/hold.rs, DOOM's plat.c) on the camera with nobody at the keys: starts programs from the
card launcher's list, holds POWER for 1.2 s, then until the program ends, and measures the gauge meanwhile. RAM only. For programs up to the tag
c-sdk-last, whose key table it knows; newer ones take a held POWER from tools/camtest.py (`hold POWER 1.5`).

    .venv/bin/python tools/gaugetest.py LINKED_FOLDER [NAME ...]      the launcher must be running, its list on the screen
    .venv/bin/python tools/gaugetest.py LINKED_FOLDER --running NAME  the program NAME is running (tools/ramlaunch.py): POWER is held for 1.2 s
                                                                      and for 2.6 s, not to the end, which would turn the camera off

LINKED_FOLDER: NAME.elf of each program as the linker made it, with symbols, `launcher.elf` too; of the same builds as on the card.
NAME: programs to try, as in the list (`drive.elf`); default: all that have a file there.

A key is pressed by changing what the program takes for it, in its own memory, over the debug link: the reading of the ladder with no key
down is put in the key's place in the table, so all that follows is the program's own work. The finger and the resistor are what is left
out. The gauge is read in the planes the screen is sent from, not on the panel: what the panel shows is for the eye.
"""
import re
import struct
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from elftools.elf.elffile import ELFFile  # noqa: E402

KEYS = ['POWER', 'UP', 'SHUTTER', 'BACK', 'M', 'PRINT', 'DOWN']         # the order of APX_BUTTON_CENTERS
CENTERS = struct.pack('<7H', 15, 132, 255, 514, 712, 791, 921)
# WITHOUT_UP in rust-sdk/apx/src/decoder.rs; the last is no key
DOOM_KEYS = bytes([28, 52, 22, 20, 56, 26, 24, 50, 48, 18, 16, 44, 14, 12, 38, 36, 6, 4, 42, 40, 10, 8, 34, 32, 2, 0])
X, Y, W, H, BAR = 88, 104, 144, 32, range(36, 132)                      # the gauge


class Program:
    def __init__(self, path):
        self.name = path.name
        with open(path, 'rb') as f:
            elf = ELFFile(f)
            self.symbols = [(s.name, s['st_value'], s['st_size']) for s in elf.get_section_by_name('.symtab').iter_symbols()]
            self.sections = [(s['sh_addr'], s.data()) for s in elf.iter_sections() if s['sh_type'] == 'SHT_PROGBITS' and s['sh_addr'] and s['sh_size']]

    def symbol(self, pattern, size=None):
        found = [a for n, a, z in self.symbols if re.search(pattern, n) and (size is None or z == size)]
        assert len(found) == 1, (self.name, pattern, found)
        return found[0]

    def key(self, key):
        """(address, bytes that press the key, bytes that let it go)."""
        if self.name == 'doom.elf':                                     # has its own way to read several keys
            at = [a + d.find(DOOM_KEYS) for a, d in self.sections if DOOM_KEYS in d]
            assert key == 'POWER' and len(at) == 1, at
            return at[0] + len(DOOM_KEYS) - 1, b'\x40', b'\x00'
        if self.name == 'drive.elf':                                    # holds the converter: the driver's last reading stays
            assert key == 'POWER'
            return self.symbol(r'^info(\.|$)', 20) + 4, struct.pack('<I', 32), bytes(4)
        n = 2 * KEYS.index(key)
        return self.symbol(r'^centers$', 14) + n, struct.pack('<H', 1023), CENTERS[n:n + 2]

    def planes(self):
        """[(address of the brightness, turned)] of the pictures that may be on their way to the screen."""
        if self.name == 'doom.elf':
            a = self.symbol(r'^plane_y$')
            return [(a, False), (a + 76800, False)]
        if self.name == 'pd1000.elf':
            return [(self.symbol(r'PANEL$', 122880), True)]
        a = self.symbol(r'PLANES$')
        return [(a, False), (a + 76800, False), (a, True)]


def gauge(read, planes):
    """How many of the 96 columns of the bar are full, or None without a gauge. `read(address, length)`. In few and small reads: a program
    answers one in each turn of its loop, 40 ms in Windup Post."""
    best = None
    for base, turned in planes:
        if turned:                                                      # picture column x is line 319 - x: a read for each column looked at
            at = lambda x: read(base + (319 - X - x) * 256 + Y + H // 2, 4)[0]
            if at(0) < 230 or at(2) > 40 or at(W - 1) < 230:
                continue
            low, high = 0, len(BAR)                                     # the full ones come first
            while low < high:
                middle = (low + high) // 2
                low, high = (middle + 1, high) if at(BAR[middle]) > 200 else (low, middle)
            full = low
        else:
            row = read(base + (Y + H // 2) * 320 + X, W)
            if row[0] < 230 or row[-1] < 230 or row[2] > 40 or row[-3] > 40:
                continue
            full = sum(row[x] > 200 for x in BAR)
            if any(row[x] > 200 for x in BAR[full:]):                   # some picture, not a bar
                continue
        best = max(best or 0, full)
    return best


class Camera:
    def __init__(self):
        from apxd import client
        self.make, self.c = client, None

    def connect(self, seconds=20):
        self.close()
        until = time.monotonic() + seconds
        while True:
            try:
                self.c = self.make()
                return self.c.info()
            except Exception:
                self.close()
                if time.monotonic() > until:
                    raise
                time.sleep(0.2)

    def close(self):
        if self.c:
            try:
                self.c.transport.close()
            except Exception:
                pass
        self.c = None

    def read(self, address, length):
        """Any address and length, in whole words."""
        start, end = address & ~3, (address + length + 3) & ~3
        data = b''.join(self.c.read(a, min(4096, end - a), width=4) for a in range(start, end, 4096))
        return data[address - start:][:length]

    def write(self, address, data):
        self.c.write(address, data, raw=True)                           # raw: in the program's own memory
        assert self.read(address, len(data)) == data, 'the write did not take'

    def logs(self):
        out = b''
        while True:
            part = self.c.logs()
            out += part
            if not part:
                return out.decode(errors='replace')


def tap(camera, program, key, seconds=0.15):
    address, down, up = program.key(key)
    camera.write(address, down)
    time.sleep(seconds)
    camera.write(address, up)
    time.sleep(0.25)


def hold(camera, program, seconds):
    """Holds POWER; [(seconds since, gauge)]. A program that goes away meanwhile ends it."""
    address, down, up = program.key('POWER')
    planes, seen = program.planes(), []
    try:
        camera.write(address, down)
        start = time.monotonic()
        while time.monotonic() - start < seconds:
            full = gauge(camera.read, planes)
            seen.append((time.monotonic() - start, full))
        camera.write(address, up)
    except Exception:
        if seconds > 3:                                                 # held to the end: the program leaves; the launcher's log tells if it did
            return seen
        # Never leave the key down: held for 2 s, it can turn the camera off.
        try:
            camera.connect(2)
            camera.write(address, up)
        except Exception as error:
            print(f'{program.name}: the link went and POWER could not be let go ({error})', file=sys.stderr)
        raise
    return seen


def judge(seen, first):
    """The problems of a series, and a line about it. `first`: when the gauge should come."""
    shown = [(t, f) for t, f in seen if f is not None]
    if len(shown) < 3:
        return ['no gauge'], ''
    problems = []
    if any(b < a for (_, a), (_, b) in zip(shown, shown[1:])):
        problems.append('it went back')
    late = [t - 3 * f / 96 for t, f in shown if f < 96]                  # after the key: debouncing, a frame, the reading over USB
    if late and not -0.1 < sorted(late)[len(late) // 2] < 0.35:
        problems.append(f'it is {sorted(late)[len(late) // 2]:.2f} s off')
    if not first - 0.1 < shown[0][0] < first + 0.6:
        problems.append(f'it came after {shown[0][0]:.2f} s')
    steps = [b - a for (_, a), (_, b) in zip(shown, shown[1:]) if b != a]
    text = f'from {shown[0][0]:.2f} s, {len(seen)} looks, behind by {sorted(late)[len(late) // 2]:.2f} s, largest step {max(steps, default=0)} of 96, last {shown[-1][1]} at {shown[-1][0]:.2f} s'
    return problems, text


def running(program):
    camera = Camera()
    build = camera.connect()['build_id']
    first = 0.65 if program.name == 'doom.elf' else 0.3
    problems, lines = [], []
    if gauge(camera.read, program.planes()) is not None:
        problems.append('a gauge before any key')
    for seconds in (1.2, 2.6):
        more, text = judge(hold(camera, program, seconds), first)
        problems += more
        lines.append(f'      {seconds} s: {text}')
        time.sleep(0.8)
        if gauge(camera.read, program.planes()) is not None:
            problems.append(f'still there after {seconds} s')
    alive = camera.connect()['build_id'] == build
    camera.close()
    if not alive:
        problems.append('another program answers')
    print(f'{"PROBLEM" if problems else "ok"}  {program.name} ({build}) {"; ".join(problems)}\n' + '\n'.join(lines), flush=True)
    sys.exit(bool(problems))


def main():
    folder = Path(sys.argv[1])
    if sys.argv[2:3] == ['--running']:
        running(Program(folder / sys.argv[3]))
    programs = {p.name: Program(p) for p in folder.glob('*.elf')}
    launcher = programs.pop('launcher.elf')
    camera, bad = Camera(), 0
    build = camera.connect()['build_id']
    text, quiet = '', time.monotonic()
    while time.monotonic() - quiet < 4:                                 # it reads all its programs after the list is up
        part = camera.logs()
        if part:
            text, quiet = text + part, time.monotonic()
        time.sleep(0.1)
    names = re.findall(r'launcher: (.+\.elf) (?:Ok|Err)', text, re.I)
    if not names:
        sys.exit(f'no list in the log of {build}: is the launcher running, with its card?\n{text[-600:]}')
    print(f'launcher {build}, {len(names)} programs: ' + ', '.join(names), flush=True)
    seen = hold(camera, launcher, 1.2)
    time.sleep(0.6)
    problems, text = judge(seen, 0.3)
    if gauge(camera.read, launcher.planes()) is not None:
        problems.append('still there after the key')
    print(f'{"PROBLEM" if problems else "ok"}  launcher.elf: {text} {"; ".join(problems)}', flush=True)
    bad += bool(problems)
    at = 0
    for name in sys.argv[2:] or [n for n in names if n.lower() in programs]:
        want = next(i for i, n in enumerate(names) if n.lower() == name.lower())
        program = programs[name.lower()]
        while at != want:
            tap(camera, launcher, 'DOWN')
            at = (at + 1) % len(names)
        camera.logs()
        press_and_go(camera, launcher)
        info = camera.connect()
        if info['build_id'] == build:
            sys.exit(f'{name} did not start: ' + camera.logs()[-400:])
        time.sleep(4)                                                   # its first pages
        first = 0.65 if program.name == 'doom.elf' else 0.3
        problems, short = judge(hold(camera, program, 1.3), first)
        time.sleep(0.8)
        if gauge(camera.read, program.planes()) is not None:
            problems.append('still there after the key')
        time.sleep(0.5)
        more, long = judge(hold(camera, program, 3.4), first)
        problems += more
        camera.close()
        time.sleep(1.5)
        back = camera.connect(25)['build_id']
        text = ''
        for _ in range(40):                                             # the list is back once its pictures and files are read
            text += camera.logs()
            if len(re.findall(r'\.elf (?:Ok|Err)', text, re.I)) >= len(names):
                break
            time.sleep(0.25)
        if back != build or 'back from a program' not in text:
            print(text[-600:])
            sys.exit(f'PROBLEM  {name}: the launcher is not back ({back})')
        print(f'{"PROBLEM" if problems else "ok"}  {name} ({info["build_id"]}), back in the list\n      short: {short}\n      long:  {long} {"; ".join(problems)}', flush=True)
        bad += bool(problems)
    camera.close()
    print(f'problems: {bad or "none"}')
    sys.exit(bool(bad))


def press_and_go(camera, launcher):
    """SHUTTER: the launcher leaves the USB at once, so the key is not let go."""
    address, down, _ = launcher.key('SHUTTER')
    try:
        camera.write(address, down)
    except Exception:
        pass
    camera.close()
    time.sleep(2.5)


if __name__ == '__main__':
    main()
