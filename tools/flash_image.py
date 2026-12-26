#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs, and says how it is written. Two layouts:

  2  (default) the starter (rust-sdk/flashboot) in 0x003000..0x01e000 and the program at 0x0e3000, its file as it is; the header has the
     BootROM load the 113 KB that hold the starter, and not the 497 of the stock application.
  1  what the two cameras got first: the starter of rust-sdk/flashboot/installed at 0x052618, the program deflated at 0x083000, a copy of the
     stock code under the starter at 0x0d7000. Made here to try the change from it to 2.

In both the stock header and bootstrap (up to 0x2200) start the camera, and the first instruction of the stock application (0x2618) is a jump
to the starter. **Going from 1 to 2 erases nothing that a start needs**: the starter and the program are written where layout 1 has nothing it
uses; then one bit of the jump is cleared, then two bits of the header's number of sectors. The settings and the album (from 0x1f8000) stay.

Files only: nothing here talks to the camera or writes its flash.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py build rust-sdk/camera-app/build/camera.elf OUT.bin [--from OLD.bin] [--layout 1]
    python3 tools/flash_image.py verify OUT.bin [PROGRAM.elf]
    python3 tools/flash_image.py plan OLD.bin OUT.bin              the writes, in order
    python3 tools/flash_image.py cuts OLD.bin OUT.bin FOLDER       the flash as it is after each point where the writing can stop
    python3 tools/flash_image.py payload OUT.bin FILE              what the installer (rust-sdk/flashwrite) carries

The same inputs give the same image. Why these layouts: re/flash-replacement.md."""
import argparse
import hashlib
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path
from random import Random

import program_file

ROOT = Path(__file__).resolve().parent.parent
STOCK = ROOT / 'dumps' / 'stock-flash.bin'
STARTER = ROOT / 'rust-sdk' / 'flashboot' / 'build' / 'flashboot.elf'
INSTALLED = ROOT / 'rust-sdk' / 'flashboot' / 'installed' / 'flashboot.elf'
VPC = ROOT / 'tools' / 'vpc' / 'target' / 'release' / 'vpc'     # its packer is better than zlib's
STOCK_SHA256 = '10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c'
SIZE, SECTOR = 0x200000, 0x1000
SETTINGS = 0x1f8000                             # from here: the settings and the album
STOCK_ENTRY, OWN_AT = 0x02000418, 0x02380000    # where the bootstrap goes; where the starter runs
LOADED_AT = 0x2200                              # what the BootROM puts at 0x02000000
ENTRY_FLASH = LOADED_AT + STOCK_ENTRY - 0x02000000


def jump(to):
    """`l.j` at the stock entry, to this place in the flash."""
    return ((to - ENTRY_FLASH) // 4).to_bytes(4, 'little')


# layout 2. The starter: its first instructions, where the jump leads, and what they copy, in two parts (rust-sdk/flashboot/flashboot.ld)
FIRST_AT = 0x012618
PARTS = [(0x003000, 0x012000), (0x013000, 0x01e000)]
STARTER_AT, STARTER_END = 0x003000, 0x01e000
PROGRAM_AT, PROGRAM_END = 0x0e3000, SETTINGS    # as in rust-sdk/flashboot/src/load.rs and rust-sdk/launcher/kernel/src/flash.rs
PROGRAM_TOP = 0x02340000                        # a program's memory ends here: the starter's pictures follow
JUMP = jump(FIRST_AT)
COUNT_AT = 0x28                                 # in the header: how many sectors the BootROM loads
COUNT, STOCK_COUNT = (994 & 0xff).to_bytes(4, 'little'), (994).to_bytes(4, 'little')    # 226: bits only cleared

# layout 1
OLD_STARTER_AT, OLD_STARTER_END = 0x052618, 0x05e000
OLD_JUMP = jump(OLD_STARTER_AT)
OLD_PROGRAM_AT, OLD_PROGRAM_END = 0x083000, 0x0d7000
OLD_TOP, OLD_UNPACKED = 0x02280000, 0x100000
DISPLACED_AT, DISPLACED_END, COPY_AT = 0x52000, 0x5e000, 0x0d7000


def stock():
    data = STOCK.read_bytes()
    if len(data) != SIZE or hashlib.sha256(data).hexdigest() != STOCK_SHA256:
        sys.exit(f'{STOCK}: not the stock dump')
    return data


def starter_parts(path, first_at):
    """The starter's first instructions, linked for `first_at` in the RAM, and what they copy."""
    _, _, entry, pieces = program_file.load(path)
    if len(pieces) < 2 or entry != OWN_AT:
        sys.exit(f'{path}: not the starter')
    first = [p for p in pieces if p[0] == first_at]
    blob = bytearray()
    for address, contents, _ in (p for p in pieces if p[0] >= OWN_AT):
        blob += bytes(address - OWN_AT - len(blob))
        blob += contents
    blob += bytes(-len(blob) % 4)
    if len(first) != 1 or len(first[0][1]) % 4:
        sys.exit(f'{path}: not the starter for this layout')
    return first[0][1], bytes(blob)


def starter_pieces(path):
    """The starter of layout 2 as [(place in the flash, bytes)]."""
    first, blob = starter_parts(path, 0x02000000 + FIRST_AT - LOADED_AT)
    if FIRST_AT + len(first) > PARTS[1][0] or len(blob) > sum(end - at for at, end in PARTS):
        sys.exit(f'{path}: too big for its place')
    size = PARTS[0][1] - PARTS[0][0]
    return [(PARTS[0][0], blob[:size]), (FIRST_AT, first), (PARTS[1][0], blob[size:])]


def can_clear(old, new):
    return not any(n & ~o for n, o in zip(new, old))


def lay_starter(image, starter):
    pieces = starter_pieces(starter)
    if any(b'FLASHBOOT: rehearsal' in data for _, data in pieces):
        sys.exit(f'{starter}: built with from-ram, which does not read the flash')
    image[STARTER_AT:STARTER_END] = b'\xff' * (STARTER_END - STARTER_AT)
    for at, data in pieces:
        image[at:at + len(data)] = data
    for at, new in ((ENTRY_FLASH, JUMP), (COUNT_AT, COUNT)):
        if not can_clear(image[at:at + 4], new):
            sys.exit(f'0x{at:06x} cannot be written without an erase')
        image[at:at + 4] = new


def bare(path):
    """The program's file as it goes into the flash: without its picture, which only the launcher shows, from a card."""
    blob = Path(path).read_bytes()
    board, build, entry, pieces = program_file.load(path)
    return program_file.build(entry, program_file.EHDR.unpack_from(blob)[7], [(*piece, 7) for piece in pieces], build, board)


def check_top(program, top):
    if any(address + memory > top for address, _, memory in program_file.load(program)[3]):
        sys.exit(f'{program}: uses memory from 0x{top:08x} on, which the starter needs')


def make(program, starter, base):
    image = bytearray(base)
    lay_starter(image, starter)
    blob = bare(program)
    check_top(program, PROGRAM_TOP)
    if len(blob) > PROGRAM_END - PROGRAM_AT:
        sys.exit(f'{program}: {len(blob)} bytes where there are {PROGRAM_END - PROGRAM_AT}: no image')
    end = -(-(PROGRAM_AT + len(blob)) // SECTOR) * SECTOR
    image[PROGRAM_AT:end] = blob + b'\xff' * (end - PROGRAM_AT - len(blob))
    return bytes(image)


def packed(blob):
    """The program as layout 1 has it."""
    with tempfile.TemporaryDirectory() as folder:
        plain, small = Path(folder, 'plain'), Path(folder, 'small')
        plain.write_bytes(blob)
        if not VPC.exists():
            sys.exit(f'{VPC} is not built: `cargo vpc` builds it')
        subprocess.run([VPC, 'deflate', plain, small], check=True)
        data = small.read_bytes()
    if zlib.decompress(data, -15) != blob:
        sys.exit('vpc deflate: not what went in')
    return b'PACK' + len(data).to_bytes(4, 'little') + len(blob).to_bytes(4, 'little') + data


def make_old(program):
    """Layout 1, over the stock flash."""
    image = bytearray(stock())
    head = b''.join(starter_parts(INSTALLED, STOCK_ENTRY))
    blob = bare(program)
    data = packed(blob)
    check_top(program, OLD_TOP)
    if OLD_STARTER_AT + len(head) > OLD_STARTER_END or len(data) > OLD_PROGRAM_END - OLD_PROGRAM_AT or len(blob) > OLD_UNPACKED:
        sys.exit(f'{program}: {len(data)} bytes packed, too big for layout 1')
    image[COPY_AT:COPY_AT + DISPLACED_END - DISPLACED_AT] = image[DISPLACED_AT:DISPLACED_END]
    image[OLD_STARTER_AT:OLD_STARTER_AT + len(head)] = head
    image[ENTRY_FLASH:ENTRY_FLASH + 4] = OLD_JUMP
    image[OLD_PROGRAM_AT:OLD_PROGRAM_AT + len(data)] = data
    return bytes(image)


def verify(image, program=None, starter=STARTER):
    """What is wrong with an image of layout 2; nothing if it is good."""
    before = stock()
    if len(image) != SIZE:
        return [f'{len(image)} bytes, not {SIZE}']
    wrong = []
    expected = bytearray(before[:STARTER_END])
    lay_starter(expected, starter)
    if image[:STARTER_END] != expected:
        wrong.append('the header, the bootstrap, the jump or the starter are not as they should be')
    size = PROGRAM_END - PROGRAM_AT
    try:
        # the file's own end: that of its last piece
        blob = image[PROGRAM_AT:PROGRAM_END]
        count = program_file.EHDR.unpack_from(blob)[10]
        size = max(p[1] + p[4] for p in (program_file.PHDR.unpack_from(blob, 52 + 32 * n) for n in range(min(count, 9))))
        blob = blob[:size]
        _, build, _, pieces = program_file.parse(blob)
        end = max(address + memory for address, _, memory in pieces)
        if end > PROGRAM_TOP:
            wrong.append('the program uses memory that the starter needs')
        if program and blob != bare(program):
            wrong.append(f'the program is not {program}')
        used = sum(len(data) for _, data in starter_pieces(starter))
        print(f'program at 0x{PROGRAM_AT:06x}: build {build}, {size} bytes of {PROGRAM_END - PROGRAM_AT}, RAM up to 0x{end:08x}; starter {used} bytes of {sum(b - a for a, b in PARTS)}')
    except (program_file.Refused, ValueError) as why:
        wrong.append(f'no program at 0x{PROGRAM_AT:06x}: {why}')
    return wrong


# One write to the flash: ('erase', sector) or ('program', address, bytes), a program staying within one page of 256 bytes.
def sector_writes(data, at):
    pages = [(page, bytes(data[page:page + 256])) for page in range(at, at + SECTOR, 256)]
    return [('erase', at)] + [('program', page, piece) for page, piece in pages if piece != b'\xff' * 256]


def steps(before, image):
    """Every write, in order, as (part, write): the program, the starter, the jump, the header."""
    if before[ENTRY_FLASH:ENTRY_FLASH + 4] not in (OLD_JUMP, JUMP):
        sys.exit('the starter goes over code that the stock firmware runs: layout 1 first')
    entry = ENTRY_FLASH & ~(SECTOR - 1)
    out = []
    sectors = [at for at in range(0, SIZE, SECTOR) if image[at:at + SECTOR] != before[at:at + SECTOR]]
    for part, start, end in (('program', PROGRAM_AT, PROGRAM_END), ('starter', STARTER_AT, STARTER_END)):
        out += [(part, w) for at in sectors if start <= at < end for w in sector_writes(image, at)]
    for part, at in (('jump', ENTRY_FLASH), ('header', COUNT_AT)):
        if image[at:at + 4] != before[at:at + 4]:
            out.append((part, ('program', at, bytes(image[at:at + 4]))))
    done = bytearray(before)
    for _, write in out:
        apply(done, write)
    if done != image:
        sys.exit(f'more than layout 2 differs between the two: 0x{next(i for i in range(SIZE) if done[i] != image[i]):06x} (entry sector 0x{entry:06x})')
    return out


def apply(flash, write):
    if write[0] == 'erase':
        flash[write[1]:write[1] + SECTOR] = b'\xff' * SECTOR
    else:
        _, at, data = write
        flash[at:at + len(data)] = bytes(a & b for a, b in zip(flash[at:at + len(data)], data))


def cut(flash, write, many):
    """What a write that stopped half-way may leave, as (name, flash). `many`: each way in which the bits that change may have changed or not."""
    out = []

    def add(name, at, data):
        state = bytearray(flash)
        state[at:at + len(data)] = data
        out.append((name, state))

    if write[0] == 'erase':
        add('low-erased', write[1], b'\xff' * (SECTOR // 2))
        random = Random(write[1])
        add('bits', write[1], bytes(b | random.getrandbits(8) for b in flash[write[1]:write[1] + SECTOR]))
        return out
    _, at, data = write
    old = bytes(flash[at:at + len(data)])
    if not many:
        add('half', at, bytes(a & b for a, b in zip(old, data))[:len(data) // 2] + old[len(data) // 2:])
        return out
    before, after = int.from_bytes(old, 'little'), int.from_bytes(old, 'little') & int.from_bytes(data, 'little')
    falling = [n for n in range(8 * len(data)) if (before ^ after) >> n & 1]
    for which in range(1, 2 ** len(falling) - 1):
        value = after | sum(1 << n for i, n in enumerate(falling) if which >> i & 1)
        add(f'value-{value:x}', at, value.to_bytes(len(data), 'little'))
    return out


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


def cuts(order, start, finish, folder):
    """One file for each different flash that stopping the writing can leave, and a list of them in cuts.txt. Of each part, the first and the last
    sector in the middle of being written, and its end; of the jump and the header everything."""
    folder.mkdir(parents=True, exist_ok=True)
    flash, seen, names = bytearray(start), set(), []

    def keep(name, state):
        key = hashlib.sha256(state).digest()
        if key not in seen:
            seen.add(key)
            (folder / f'{name}.bin').write_bytes(state)
            names.append(name)

    keep('0000-before', flash)
    erases = {part: [w[1] for p, w in order if p == part and w[0] == 'erase'] for part, _ in order}
    for n, (part, write) in enumerate(order, 1):
        close = part in ('jump', 'header')
        ends = erases[part] and write[1] & ~(SECTOR - 1) in (erases[part][0], erases[part][-1]) and (write[0] == 'erase' or write[1] % SECTOR == 0)
        last = n == len(order) or order[n][0] != part
        if close or ends:
            for how, state in cut(flash, write, close):
                keep(f'{n:04}-{part}-{how}', state)
        apply(flash, write)
        if last:
            keep(f'{n:04}-{part}-done', flash)
    if flash != bytearray(finish):
        sys.exit('the writes do not make the image')
    (folder / 'cuts.txt').write_text('\n'.join(names) + '\n')
    print(f'{len(names)} states in {folder}, of {len(order)} writes')


def payload(image):
    """What the installer (rust-sdk/flashwrite) carries: "VPI3"; how many sectors of the program and of the starter; the checksums of the three
    first stock sectors, and of the twelve that hold the starter of layout 1; the sectors, each with its address; a checksum of all that."""
    wrong = verify(image)
    if wrong:
        sys.exit('\n'.join(wrong))
    size = max(p[1] + p[4] for p in (program_file.PHDR.unpack_from(image, PROGRAM_AT + 52 + 32 * n) for n in range(program_file.EHDR.unpack_from(image, PROGRAM_AT)[10])))
    program = list(range(PROGRAM_AT, PROGRAM_AT + size, SECTOR))
    starter = list(range(STARTER_AT, STARTER_END, SECTOR))
    before, old = stock(), bytearray(stock())
    head = b''.join(starter_parts(INSTALLED, STOCK_ENTRY))
    old[OLD_STARTER_AT:OLD_STARTER_AT + len(head)] = head
    sums = [before[at:at + SECTOR] for at in range(0, STARTER_AT, SECTOR)] + [old[at:at + SECTOR] for at in range(DISPLACED_AT, DISPLACED_END, SECTOR)]
    out = b'VPI3' + len(program).to_bytes(4, 'little') + len(starter).to_bytes(4, 'little')
    out += b''.join(zlib.crc32(s).to_bytes(4, 'little') for s in sums)
    out += b''.join(at.to_bytes(4, 'little') + image[at:at + SECTOR] for at in program + starter)
    return out + zlib.crc32(out).to_bytes(4, 'little')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--starter', type=Path, default=STARTER)
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('build')
    p.add_argument('program', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--layout', type=int, choices=[1, 2], default=2)
    p.add_argument('--from', dest='base', type=Path, help='the flash that it is written over; else the stock one')
    p = commands.add_parser('payload')
    p.add_argument('image', type=Path)
    p.add_argument('out', type=Path)
    p = commands.add_parser('stock')
    p.add_argument('out', type=Path)
    p = commands.add_parser('verify')
    p.add_argument('image', type=Path)
    p.add_argument('program', type=Path, nargs='?')
    p = commands.add_parser('plan')
    p.add_argument('old', type=Path)
    p.add_argument('image', type=Path)
    p = commands.add_parser('cuts')
    p.add_argument('old', type=Path)
    p.add_argument('image', type=Path)
    p.add_argument('out', type=Path)
    args = parser.parse_args()
    if getattr(args, 'out', None) and args.out.name.lower() == 'destbin.bin':
        sys.exit('never that name: the stock firmware puts such a file on the flash by itself (re/stock-updater.md)')
    if args.command == 'build':
        if args.layout == 1:
            args.out.write_bytes(make_old(args.program))
            return
        image = make(args.program, args.starter, args.base.read_bytes() if args.base else stock())
        wrong = verify(image, args.program, args.starter)
        if wrong:
            sys.exit('\n'.join(wrong))
        args.out.write_bytes(image)
    elif args.command == 'stock':
        packer = zlib.compressobj(9, zlib.DEFLATED, -15)
        args.out.write_bytes(packer.compress(stock()[:SETTINGS]) + packer.flush())
    elif args.command == 'payload':
        args.out.write_bytes(payload(args.image.read_bytes()))
    elif args.command == 'verify':
        wrong = verify(args.image.read_bytes(), args.program, args.starter)
        sys.exit('\n'.join(wrong) if wrong else 0)
    else:
        old, image = args.old.read_bytes(), args.image.read_bytes()
        order = steps(old, image)
        if args.command == 'plan':
            plan(order)
        else:
            cuts(order, old, image, args.out)


if __name__ == '__main__':
    main()
