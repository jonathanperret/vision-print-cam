#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs: the stock flash, our starter (rust-sdk/flashboot), the
program at 0x100000, and one of two ways into the starter:

  jump    (default) the first instruction of the stock entry (0x2618) becomes a jump to the starter at 0x52618: bits only cleared
  header  two words of the header name the starter at 0x0c0000 in place of the stock application, which stays as it is

Files only: nothing here talks to the camera or writes its flash.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py [--switch header] build rust-sdk/camera-app/build/camera.elf OUT.bin
    python3 tools/flash_image.py verify OUT.bin [PROGRAM.elf]
    python3 tools/flash_image.py plan OUT.bin [--restore]          the writes, in order: to put it on, or to bring the stock flash back
    python3 tools/flash_image.py cuts OUT.bin FOLDER [--restore]   the flash as it is after each point where the writing can stop

The same inputs give the same image. Why this layout: re/flash-replacement.md."""
import argparse
import hashlib
import sys
from pathlib import Path
from random import Random

import program_file

ROOT = Path(__file__).resolve().parent.parent
STOCK = ROOT / 'dumps' / 'stock-flash.bin'
STARTER = ROOT / 'rust-sdk' / 'flashboot' / 'build' / 'flashboot.elf'
STOCK_SHA256 = '10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c'
SIZE, SECTOR = 0x200000, 0x1000
STOCK_ENTRY, OWN_AT = 0x02000418, 0x02380000     # where the bootstrap goes; where the starter runs
ENTRY_FLASH = 0x2618                             # STOCK_ENTRY's place in the flash
PROGRAM_AT, PROGRAM_END = 0x100000, 0x1f8000     # as in rust-sdk/flashboot/src/main.rs; the stock settings begin where it ends
# jump: stock code that a power-on does not run, and its end (seen in the emulator)
JUMP_CODE_AT, JUMP_END = 0x52618, 0x5e500
JUMP = ((JUMP_CODE_AT - ENTRY_FLASH) // 4).to_bytes(4, 'little')                  # `l.j`
# header: stock assets that a power-on does not read (seen in the emulator), loaded to 0x02000000 and entered at STOCK_ENTRY
HEADER_BASE, HEADER_END = 0x0c0000, PROGRAM_AT
HEADER_CODE_AT = HEADER_BASE + (STOCK_ENTRY - 0x02000000)
# The header's fields: 'BLDR', the first 512-byte sector of what the BootROM loads, and how many.
MAGIC_AT, FIRST_AT, COUNT_AT = 0x04, 0x24, 0x28


def stock():
    data = STOCK.read_bytes()
    if len(data) != SIZE or hashlib.sha256(data).hexdigest() != STOCK_SHA256:
        sys.exit(f'{STOCK}: not the stock dump')
    return data


def starter_bytes(path):
    """The starter as it lies in the flash: its first instructions, which run anywhere, then what they copy."""
    _, _, entry, pieces = program_file.load(path)
    if len(pieces) < 2 or pieces[0][0] != STOCK_ENTRY or entry != OWN_AT or pieces[1][0] != OWN_AT:
        sys.exit(f'{path}: not the starter')
    first = pieces[0][1]
    blob = bytearray()
    for address, contents, _ in pieces[1:]:
        blob += bytes(address - OWN_AT - len(blob))
        blob += contents
    blob += bytes(-len(blob) % 4)
    if len(first) % 4:
        sys.exit(f'{path}: not the starter')
    return first + bytes(blob)


def laid_out(starter, switch):
    """The stock flash with the starter in it and the way into it."""
    image = bytearray(stock())
    head = starter_bytes(starter)
    at, end = (JUMP_CODE_AT, JUMP_END) if switch == 'jump' else (HEADER_CODE_AT, HEADER_END)
    if at + len(head) > end:
        sys.exit(f'{starter}: too big for its place')
    image[at:at + len(head)] = head
    if switch == 'jump':
        if any(new & ~old for new, old in zip(JUMP, image[ENTRY_FLASH:ENTRY_FLASH + 4])):
            sys.exit('the jump to the starter cannot be written without an erase')
        image[ENTRY_FLASH:ENTRY_FLASH + 4] = JUMP
    else:
        count = (at - HEADER_BASE + len(head) + 511) // 512
        image[FIRST_AT:FIRST_AT + 4] = (HEADER_BASE // 512).to_bytes(4, 'little')
        image[COUNT_AT:COUNT_AT + 4] = count.to_bytes(4, 'little')
    return image


def switch_of(image):
    return 'jump' if image[ENTRY_FLASH:ENTRY_FLASH + 4] == JUMP else 'header'


def make(program, starter, switch):
    image = laid_out(starter, switch)
    blob = Path(program).read_bytes()
    _, _, _, pieces = program_file.load(program)
    if PROGRAM_AT + len(blob) > PROGRAM_END:
        sys.exit(f'{program}: {len(blob)} bytes, more than the {PROGRAM_END - PROGRAM_AT} there are')
    if any(address + memory > OWN_AT for address, _, memory in pieces):
        sys.exit(f'{program}: uses the starter\'s memory, from 0x{OWN_AT:08x} on')
    image[PROGRAM_AT:PROGRAM_AT + len(blob)] = blob
    return bytes(image)


# One write to the flash: ('erase', sector) or ('program', address, bytes), a program staying within one page of 256 bytes.
def programs(data, at, length):
    out = []
    for page in range(at, at + length, 256):
        piece = bytes(data[page:page + 256])
        if piece != b'\xff' * len(piece):
            out.append(('program', page, piece))
    return out


def sector_writes(data, at):
    return [('erase', at)] + programs(data, at, SECTOR)


ZERO_MAGIC = ('program', MAGIC_AT, bytes(4))


def header_sector(data):
    """Erase sector 0 and write it again, the four bytes of the magic last. Whoever calls it has zeroed the magic first (ZERO_MAGIC, which
    only clears bits), so that no part of the erase leaves a header over half a sector."""
    bare = bytearray(data[:SECTOR])
    bare[MAGIC_AT:MAGIC_AT + 4] = b'\xff' * 4
    return [('erase', 0)] + programs(bare, 256, SECTOR - 256) + programs(bare, 0, 256) + [('program', MAGIC_AT, bytes(data[MAGIC_AT:MAGIC_AT + 4]))]


def steps(image, restore=False):
    """Every write, in order, as (part, write); the parts are named in re/flash-replacement.md."""
    before = stock()
    sectors = [at for at in range(0, SIZE, SECTOR) if image[at:at + SECTOR] != before[at:at + SECTOR]]
    program = [s for s in sectors if PROGRAM_AT <= s < PROGRAM_END]
    others = [s for s in sectors if s not in program and s != 0]
    out = []

    def add(part, writes):
        out.extend((part, w) for w in writes)

    if restore:
        add('no-header', [ZERO_MAGIC])
        for s in others + program:
            add('no-header', sector_writes(before, s))
        add('no-header', header_sector(before))
        return out
    switch = switch_of(image)
    entry = ENTRY_FLASH & ~(SECTOR - 1)
    for s in others:
        if not (switch == 'jump' and s == entry):
            add('starter', sector_writes(image, s))
    if switch == 'jump':
        add('jump', [('program', ENTRY_FLASH, JUMP)])
    else:
        add('switch', [ZERO_MAGIC] + header_sector(image))
    for s in program:
        add('program', sector_writes(image, s))
    return out


def apply(flash, write):
    if write[0] == 'erase':
        flash[write[1]:write[1] + SECTOR] = b'\xff' * SECTOR
    else:
        _, at, data = write
        flash[at:at + len(data)] = bytes(a & b for a, b in zip(flash[at:at + len(data)], data))


def cut(flash, write, many):
    """What a write that stopped half-way may leave, as (name, flash). `many`: also bytes and bits in between."""
    random = Random(write[1])
    out = []

    def add(name, at, data):
        state = bytearray(flash)
        state[at:at + len(data)] = data
        out.append((name, state))

    if write[0] == 'erase':
        at, old = write[1], bytes(flash[write[1]:write[1] + SECTOR])
        add('low-erased', at, b'\xff' * (SECTOR // 2))
        add('high-erased', at + SECTOR // 2, b'\xff' * (SECTOR // 2))
        if many:
            for n in (1, 2, 3):     # each bit has risen or not
                add(f'bits{n}', at, bytes(b | random.getrandbits(8) for b in old))
    else:
        _, at, data = write
        old = bytes(flash[at:at + len(data)])
        done = bytes(a & b for a, b in zip(old, data))
        half = len(data) // 2
        add('half', at, done[:half] + old[half:])
        if many:
            add('first-byte', at, done[:1] + old[1:])
            add('all-but-last-byte', at, done[:-1] + old[-1:])
            for n in (1, 2, 3):     # each bit has fallen or not
                add(f'bits{n}', at, bytes(a & (b | random.getrandbits(8)) for a, b in zip(old, data)))
    return out


def verify(image, program=None, starter=STARTER):
    before = stock()
    wrong = []
    if len(image) != SIZE:
        return [f'{len(image)} bytes, not {SIZE}']
    switch = switch_of(image)
    if image[:PROGRAM_AT] != laid_out(starter, switch)[:PROGRAM_AT]:
        wrong.append(f'below the program, the image is not the stock flash with the starter and the {switch} into it')
    if image[PROGRAM_END:] != before[PROGRAM_END:]:
        wrong.append('the settings sectors differ from the stock flash')
    try:
        _, build, entry, pieces = program_file.parse(image[PROGRAM_AT:PROGRAM_END])
        end = max(address + memory for address, _, memory in pieces)
        if end > OWN_AT:
            wrong.append('the program uses the starter\'s memory')
        print(f'{switch}; program at 0x{PROGRAM_AT:06x}: build {build}, entry 0x{entry:08x}, RAM up to 0x{end:08x}')
    except program_file.Refused as why:
        wrong.append(f'no program at 0x{PROGRAM_AT:06x}: {why}')
    if program:
        blob = Path(program).read_bytes()
        if image[PROGRAM_AT:PROGRAM_AT + len(blob)] != blob or image[PROGRAM_AT + len(blob):PROGRAM_END] != before[PROGRAM_AT + len(blob):PROGRAM_END]:
            wrong.append(f'the program is not {program}')
    return wrong


def plan(order):
    erases = sum(w[0] == 'erase' for _, w in order)
    print(f'{len(order)} writes: {erases} sector erases and {len(order) - erases} programs of at most a page, in this order:')
    runs = []
    for name, write in order:
        at = write[1] & ~(SECTOR - 1)
        if not runs or runs[-1][0] != name or at not in (runs[-1][2] - SECTOR, runs[-1][2]):
            runs.append([name, at, at + SECTOR, 0, 0])
        runs[-1][2] = max(runs[-1][2], at + SECTOR)
        runs[-1][3 if write[0] == 'erase' else 4] += 1
    for name, start, end, erased, written in runs:
        print(f'  {name:10} 0x{start:06x}..0x{end:06x}  {erased} erases, {written} programs')


def cuts(order, start, finish, folder, samples):
    """One file for each different flash that stopping the writing can leave, and a list of them in cuts.txt."""
    folder.mkdir(parents=True, exist_ok=True)
    flash, seen, names = bytearray(start), set(), []

    def keep(name, state):
        key = hashlib.sha256(state).digest()
        if key not in seen:
            seen.add(key)
            (folder / f'{name}.bin').write_bytes(state)
            names.append(name)

    keep('0000-before', flash)
    for n, (name, write) in enumerate(order, 1):
        # every write below 0x3000 (header, bootstrap, entry) and of the switch; of the others, what matters of each sector
        close = name in ('switch', 'jump') or write[1] < 0x3000
        wanted = close or write[0] == 'erase' or n == len(order) or order[n][0] != name
        if wanted:
            for how, state in cut(flash, write, close):
                keep(f'{n:04}-{name}-{how}', state)
            if name == 'jump':
                random = Random(1)
                for k in range(samples):
                    state = bytearray(flash)
                    state[ENTRY_FLASH:ENTRY_FLASH + 4] = bytes(a & (b | random.getrandbits(8)) for a, b in zip(flash[ENTRY_FLASH:ENTRY_FLASH + 4], JUMP))
                    keep(f'{n:04}-{name}-sample{k:03}', state)
        apply(flash, write)
        if wanted:
            keep(f'{n:04}-{name}-after-{write[0]}-{write[1]:06x}', flash)
    if flash != bytearray(finish):
        sys.exit('the writes do not make the image')
    (folder / 'cuts.txt').write_text('\n'.join(names) + '\n')
    print(f'{len(names)} states in {folder}, of {len(order)} writes')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--starter', type=Path, default=STARTER)
    parser.add_argument('--switch', choices=['jump', 'header'], default='jump', help='for build')
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('build')
    p.add_argument('program', type=Path)
    p.add_argument('out', type=Path)
    p = commands.add_parser('verify')
    p.add_argument('image', type=Path)
    p.add_argument('program', type=Path, nargs='?')
    p = commands.add_parser('plan')
    p.add_argument('image', type=Path)
    p.add_argument('--restore', action='store_true')
    p = commands.add_parser('cuts')
    p.add_argument('image', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--restore', action='store_true')
    p.add_argument('--samples', type=int, default=0, help='so many more partly written values of the jump')
    args = parser.parse_args()
    if getattr(args, 'out', None) and args.out.name.lower() == 'destbin.bin':
        sys.exit('never that name: the stock firmware puts such a file on the flash by itself (re/stock-updater.md)')
    if args.command == 'build':
        image = make(args.program, args.starter, args.switch)
        wrong = verify(image, args.program, args.starter)
        if wrong:
            sys.exit('\n'.join(wrong))
        args.out.write_bytes(image)
        before = stock()
        sectors = sum(image[at:at + SECTOR] != before[at:at + SECTOR] for at in range(0, SIZE, SECTOR))
        print(f'{args.out}: {sectors} sectors differ from the stock flash, sha256 {hashlib.sha256(image).hexdigest()}')
        return
    image = args.image.read_bytes()
    if args.command == 'verify':
        wrong = verify(image, args.program, args.starter)
        sys.exit('\n'.join(wrong) if wrong else 0)
    order = steps(image, args.restore)
    if args.command == 'plan':
        plan(order)
    else:
        start, finish = (image, stock()) if args.restore else (stock(), image)
        cuts(order, start, finish, args.out, args.samples)


if __name__ == '__main__':
    main()
