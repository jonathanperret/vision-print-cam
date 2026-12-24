#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs: the stock flash, with the stock entry's first instruction
made a jump to our starter (rust-sdk/flashboot), which takes the program from 0x100000. Files only: nothing here talks to the camera or
writes its flash.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py build rust-sdk/camera-app/build/camera.elf OUT.bin
    python3 tools/flash_image.py verify OUT.bin [PROGRAM.elf]
    python3 tools/flash_image.py plan OUT.bin                     what differs from the stock flash, in the order to write it
    python3 tools/flash_image.py interrupted OUT.bin N OUT2.bin   the flash after N steps of that order, the next sector erased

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
STOCK_ENTRY, ENTRY_AT, OWN_AT = 0x02000418, 0x02050418, 0x02380000
STARTER_AT = ENTRY_AT - RAM_AT          # 0x52618: stock code that a power-on does not reach (seen in the emulator)
PATCH_AT = STOCK_ENTRY - RAM_AT         # 0x2618
# `l.j ENTRY_AT` at STOCK_ENTRY. It only clears bits of the stock word, so it is written without erasing anything.
PATCH = ((ENTRY_AT - STOCK_ENTRY) // 4).to_bytes(4, 'little')
LOADED_END = 0x5e500                    # the starter's place ends before the next code that a power-on runs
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
    if any(new & ~old for new, old in zip(PATCH, image[PATCH_AT:PATCH_AT + 4])):
        sys.exit('the jump to the starter cannot be written without an erase')
    image[PATCH_AT:PATCH_AT + 4] = PATCH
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
    """What to write, in this order, as (flash address, erase first). The starter first, which the stock firmware can do without; then the
    four bytes of the jump, with no erase: from there on the camera runs the starter, which goes to the USB loader while there is no good
    program; then the program."""
    sectors = changed(image)
    starter = [s for s in sectors if STARTER_AT & ~(SECTOR - 1) <= s < PROGRAM_AT]
    program = [s for s in sectors if PROGRAM_AT <= s < PROGRAM_END]
    patch = PATCH_AT & ~(SECTOR - 1)
    if sorted(starter + program + [patch]) != sectors:
        sys.exit('the image changes sectors that no step writes')
    return [(s, True) for s in starter] + [(patch, False)] + [(s, True) for s in program]


def verify(image, program=None, starter=STARTER):
    before = stock()
    wrong = []
    if len(image) != SIZE:
        return [f'{len(image)} bytes, not {SIZE}']
    head = starter_bytes(starter)
    expected = bytearray(before)
    expected[PATCH_AT:PATCH_AT + 4] = PATCH
    expected[STARTER_AT:STARTER_AT + len(head)] = head
    if image[:PROGRAM_AT] != expected[:PROGRAM_AT]:
        wrong.append('below the program, the image is not the stock flash with the jump and the starter')
    if image[PROGRAM_END:] != before[PROGRAM_END:]:
        wrong.append('the settings sectors differ from the stock flash')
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
        print(f'{len(order)} steps of one 4 KiB sector:')
        runs = []
        for at, erase in order:
            if runs and runs[-1][1] == at and runs[-1][2] == erase:
                runs[-1][1] = at + SECTOR
            else:
                runs.append([at, at + SECTOR, erase])
        for start, end, erase in runs:
            how = f'{(end - start) // SECTOR} sectors, erased and written' if erase else f'4 bytes at 0x{PATCH_AT:06x}, written without an erase'
            print(f'  0x{start:06x}..0x{end:06x}  {how}')
        return
    if not 0 <= args.steps <= len(order):
        sys.exit(f'there are {len(order)} steps')
    out = bytearray(stock())
    for at, _ in order[:args.steps]:
        out[at:at + SECTOR] = image[at:at + SECTOR]
    if args.steps < len(order):
        at, erase = order[args.steps]
        if erase:
            out[at:at + SECTOR] = b'\xff' * SECTOR
    args.out.write_bytes(out)


if __name__ == '__main__':
    main()
