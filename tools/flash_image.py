#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs: the stock flash, with our starter (rust-sdk/flashboot)
where the stock start-up's first call goes, and the program behind it. Files only: nothing here talks to the camera or writes its flash.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py build rust-sdk/camera-app/build/camera.elf OUT.bin
    python3 tools/flash_image.py verify OUT.bin [PROGRAM.elf]
    python3 tools/flash_image.py plan OUT.bin                     the sectors that differ from the stock flash, in the order to write them
    python3 tools/flash_image.py interrupted OUT.bin N OUT2.bin   the flash after N steps of that order, the next sector left erased

The same inputs give the same image. Why this layout: re/flash-replacement.md."""
import argparse
import hashlib
import sys
from pathlib import Path

import program_file

ROOT = Path(__file__).resolve().parent.parent
STOCK = ROOT / 'dumps' / 'stock-flash.bin'
STARTER = ROOT / 'rust-sdk' / 'flashboot' / 'build' / 'flashboot.elf'
STOCK_SHA256 = '10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c'
SIZE, SECTOR = 0x200000, 0x1000
RAM_AT = 0x02000000 - 0x2200            # RAM address of a byte of the application = flash offset + this
ENTRY_AT, OWN_AT = 0x02036398, 0x02380000
STARTER_AT = ENTRY_AT - RAM_AT          # 0x38598
LOADED_END = 0x2200 + 994 * 512         # what the BootROM loads ends here
PROGRAM_AT, PROGRAM_END = 0x100000, 0x1f8000     # as in rust-sdk/flashboot/src/main.rs


def stock():
    data = STOCK.read_bytes()
    if len(data) != SIZE or hashlib.sha256(data).hexdigest() != STOCK_SHA256:
        sys.exit(f'{STOCK}: not the stock dump')
    return data


def starter_bytes(path):
    """The starter as it lies in the flash from STARTER_AT on: its first instructions, then what they copy."""
    _, _, entry, pieces = program_file.load(path)
    if len(pieces) < 2 or pieces[0][0] != ENTRY_AT or entry != OWN_AT or pieces[1][0] != OWN_AT:
        sys.exit(f'{path}: not the starter')
    first = pieces[0][1]
    blob = bytearray()
    for address, contents, _ in pieces[1:]:
        blob += bytes(address - OWN_AT - len(blob))
        blob += contents
    blob += bytes(-len(blob) % 4)
    both = first + bytes(blob)
    if len(first) % 4 or STARTER_AT + len(both) > LOADED_END:
        sys.exit(f'{path}: too big for its place')
    return both


def make(program, starter):
    image = bytearray(stock())
    head = starter_bytes(starter)
    image[STARTER_AT:STARTER_AT + len(head)] = head
    blob = Path(program).read_bytes()
    _, _, _, pieces = program_file.load(program)
    if PROGRAM_AT + len(blob) > PROGRAM_END:
        sys.exit(f'{program}: {len(blob)} bytes, more than the {PROGRAM_END - PROGRAM_AT} there are')
    if any(address + memory > OWN_AT for address, _, memory in pieces):
        sys.exit(f'{program}: uses the starter\'s memory, from 0x{OWN_AT:08x} on')
    image[PROGRAM_AT:PROGRAM_AT + len(blob)] = blob
    return bytes(image)


def changed(image):
    before = stock()
    return [at for at in range(0, SIZE, SECTOR) if image[at:at + SECTOR] != before[at:at + SECTOR]]


def steps(image):
    """The sectors in the order to write them: the program first, which the stock firmware does not need to start; then the starter, the
    sector with the first call (0x38000) last: until it is written, the stock start-up runs stock code there."""
    sectors = changed(image)
    program = [s for s in sectors if s >= PROGRAM_AT]
    rest = [s for s in sectors if 0x39000 <= s < PROGRAM_AT]
    last = [s for s in sectors if s == 0x38000]
    if program + rest + last != sorted(program) + sorted(rest) + last or len(program) + len(rest) + len(last) != len(sectors):
        sys.exit('the image changes sectors that no step writes')
    return program + rest + last


def verify(image, program=None, starter=STARTER):
    before = stock()
    wrong = []
    if len(image) != SIZE:
        return [f'{len(image)} bytes, not {SIZE}']
    if image[:0x38000] != before[:0x38000]:
        wrong.append('something before 0x38000 differs from the stock flash: the header, the first start-up or the entry')
    if image[0x38000:STARTER_AT] != before[0x38000:STARTER_AT]:
        wrong.append('the start of sector 0x38000 differs from the stock flash')
    if image[PROGRAM_END:] != before[PROGRAM_END:]:
        wrong.append('the settings sectors differ from the stock flash')
    head = starter_bytes(starter)
    if image[STARTER_AT:STARTER_AT + len(head)] != head:
        wrong.append(f'the starter at 0x{STARTER_AT:05x} is not {starter}')
    if image[STARTER_AT + len(head):PROGRAM_AT] != before[STARTER_AT + len(head):PROGRAM_AT]:
        wrong.append('something between the starter and the program differs from the stock flash')
    try:
        _, build, entry, pieces = program_file.parse(image[PROGRAM_AT:PROGRAM_END])
        end = max(address + memory for address, _, memory in pieces)
        if end > OWN_AT:
            wrong.append('the program uses the starter\'s memory')
        print(f'program at 0x{PROGRAM_AT:06x}: build {build}, entry 0x{entry:08x}, RAM up to 0x{end:08x}')
    except program_file.Refused as why:
        wrong.append(f'no program at 0x{PROGRAM_AT:06x}: {why}')
    if program:
        blob = Path(program).read_bytes()
        if image[PROGRAM_AT:PROGRAM_AT + len(blob)] != blob or image[PROGRAM_AT + len(blob):PROGRAM_END] != before[PROGRAM_AT + len(blob):PROGRAM_END]:
            wrong.append(f'the program is not {program}')
    return wrong


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--starter', type=Path, default=STARTER)
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('build')
    p.add_argument('program', type=Path)
    p.add_argument('out', type=Path)
    p = commands.add_parser('verify')
    p.add_argument('image', type=Path)
    p.add_argument('program', type=Path, nargs='?')
    commands.add_parser('plan').add_argument('image', type=Path)
    p = commands.add_parser('interrupted')
    p.add_argument('image', type=Path)
    p.add_argument('steps', type=int)
    p.add_argument('out', type=Path)
    args = parser.parse_args()
    if getattr(args, 'out', None) and args.out.name.lower() == 'destbin.bin':
        sys.exit('never that name: the stock firmware puts such a file on the flash by itself (re/stock-updater.md)')
    if args.command == 'build':
        image = make(args.program, args.starter)
        wrong = verify(image, args.program, args.starter)
        if wrong:
            sys.exit('\n'.join(wrong))
        args.out.write_bytes(image)
        print(f'{args.out}: {len(changed(image))} sectors differ from the stock flash, sha256 {hashlib.sha256(image).hexdigest()}')
        return
    image = args.image.read_bytes()
    if args.command == 'verify':
        wrong = verify(image, args.program, args.starter)
        sys.exit('\n'.join(wrong) if wrong else 0)
    order = steps(image)
    if args.command == 'plan':
        print(f'{len(order)} sectors of 4 KiB, in this order:')
        runs = []
        for at in order:
            if runs and runs[-1][1] == at:
                runs[-1][1] = at + SECTOR
            else:
                runs.append([at, at + SECTOR])
        for start, end in runs:
            print(f'  0x{start:06x}..0x{end:06x}  {(end - start) // SECTOR} sectors')
        return
    if not 0 <= args.steps <= len(order):
        sys.exit(f'there are {len(order)} steps')
    out = bytearray(stock())
    for at in order[:args.steps]:
        out[at:at + SECTOR] = image[at:at + SECTOR]
    if args.steps < len(order):
        at = order[args.steps]
        out[at:at + SECTOR] = b'\xff' * SECTOR
    args.out.write_bytes(out)


if __name__ == '__main__':
    main()
