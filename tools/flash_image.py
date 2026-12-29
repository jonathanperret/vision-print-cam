#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs, and says how it is written.

The stock header and bootstrap (up to 0x2200) start the camera, and the first instruction of the stock application (0x2618) is a jump to ours:

  0x000000..0x003000  the stock header, bootstrap and entry, but for two words: the jump, and in the header the number of sectors that the BootROM
                      loads, the 113 KB that hold the starter and not the 497 of the stock application
  0x003000..0x01e000  the starter (rust-sdk/flashboot); in the middle of it, sector 0x012000: where the jump leads, and the chooser
  0x01e000..0x039000  the same 27 sectors once more: the chooser (rust-sdk/flashboot/src/chooser.rs) takes the copy that is whole, so the starter
                      can be replaced, one copy after the other
  0x0e3000..0x1f8000  the program, its file as it is
  0x1f8000..          the settings and the album, which stay

**Over the stock flash there is a moment when nothing starts**: the starter lies over code that the stock firmware runs. It lasts from the first
write of the second copy to the jump, which is made as soon as that copy and sector 0x012000 are in. Both words are changed by clearing bits.
**Over our own, sector 0x012000 is never written again**, and one copy of the starter is always whole.

Files only: nothing here talks to the camera or writes its flash.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py build rust-sdk/camera-app/build/camera.elf OUT.bin [--from OLD.bin]
    python3 tools/flash_image.py verify OUT.bin [PROGRAM.elf]
    python3 tools/flash_image.py plan OLD.bin OUT.bin              the writes, in order
    python3 tools/flash_image.py cuts OLD.bin OUT.bin FOLDER       the flash as it is after each point where the writing can stop
    python3 tools/flash_image.py payload OUT.bin FILE              what the installer (rust-sdk/flashwrite) carries

`--starter FILE.elf`: another build of the starter than rust-sdk/flashboot/build/flashboot.elf, such as the one that the cameras have
(rust-sdk/flashboot/installed/flashboot.elf). Sector 0x012000 is always the one of the build.

The same inputs give the same image. Why this layout: re/flash-replacement.md."""
import argparse
import hashlib
import sys
import zlib
from pathlib import Path
from random import Random

import program_file

ROOT = Path(__file__).resolve().parent.parent
STOCK = ROOT / 'dumps' / 'stock-flash.bin'
STARTER = ROOT / 'rust-sdk' / 'flashboot' / 'build' / 'flashboot.elf'
STOCK_SHA256 = '10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c'
SIZE, SECTOR = 0x200000, 0x1000
SETTINGS = 0x1f8000                             # from here: the settings and the album
STOCK_ENTRY, OWN_AT = 0x02000418, 0x02380000    # where the bootstrap goes; where the starter runs
LOADED_AT = 0x2200                              # what the BootROM puts at 0x02000000
ENTRY_FLASH = LOADED_AT + STOCK_ENTRY - 0x02000000


def jump(to):
    """`l.j` at the stock entry, to this place in the flash."""
    return ((to - ENTRY_FLASH) // 4).to_bytes(4, 'little')


# The starter: what the chooser copies to OWN_AT, in two parts around the sector of the first instructions (rust-sdk/flashboot/flashboot.ld)
FIRST_AT = 0x012618                             # where the jump leads; the chooser follows
PARTS = [(0x003000, 0x012000), (0x013000, 0x01e000)]
STARTER_AT, STARTER_END = 0x003000, 0x01e000
ENTRY_AT, ENTRY_END = 0x012000, 0x013000
RECORD_AT = 0x01dff0
SPARE = STARTER_END - STARTER_AT                # the other copy is so much further
SPARE_END = STARTER_END + SPARE
PROGRAM_AT, PROGRAM_END = 0x0e3000, SETTINGS    # as in rust-sdk/flashboot/src/load.rs and rust-sdk/kernel/src/flash.rs
PROGRAM_TOP = 0x02340000                        # a program's memory ends here: the starter's pictures follow
JUMP = jump(FIRST_AT)
COUNT_AT = 0x28                                 # in the header: how many sectors the BootROM loads
COUNT = (994 & 0xff).to_bytes(4, 'little')      # 226, from 994: bits only cleared

REHEARSAL = b'FLASHBOOT: rehearsal'             # what a starter built with from-ram says (rust-sdk/flashboot/rehearsal.py)


def stock():
    data = STOCK.read_bytes()
    if len(data) != SIZE or hashlib.sha256(data).hexdigest() != STOCK_SHA256:
        sys.exit(f'{STOCK}: not the stock dump')
    return data


def starter_blob(path):
    """What the chooser copies to OWN_AT."""
    _, _, entry, pieces = program_file.load(path)
    if len(pieces) < 2 or entry != OWN_AT:
        sys.exit(f'{path}: not the starter')
    blob = bytearray()
    for address, contents, _ in (p for p in pieces if p[0] >= OWN_AT):
        blob += bytes(address - OWN_AT - len(blob))
        blob += contents
    return bytes(blob + bytes(-len(blob) % 4))


def record(blob):
    """What the chooser checks a starter with."""
    plain = running = 0
    for i in range(0, len(blob), 4):
        plain = plain + int.from_bytes(blob[i:i + 4], 'little') & 0xffffffff
        running = running + plain & 0xffffffff
    return b''.join(n.to_bytes(4, 'little') for n in (int.from_bytes(b'VPCS', 'big'), len(blob), plain, running))


def entry_code():
    """The first instructions and the chooser, as the build has them: in every camera the same."""
    first = [p[1] for p in program_file.load(STARTER)[3] if p[0] == 0x02000000 + FIRST_AT - LOADED_AT]
    if len(first) != 1 or FIRST_AT + len(first[0]) > ENTRY_END:
        sys.exit(f'{STARTER}: no first instructions, or too many')
    return first[0]


def starter_place(starter):
    """One of the starter's two places, with the sector of the first instructions: 27 sectors."""
    blob = starter_blob(starter)
    size = PARTS[0][1] - PARTS[0][0]
    if len(blob) > size + RECORD_AT - PARTS[1][0]:
        sys.exit(f'{starter}: too big for its place')
    both = bytearray(b'\xff' * SPARE)
    for at, data in ((PARTS[0][0], blob[:size]), (PARTS[1][0], blob[size:]), (RECORD_AT, record(blob)), (FIRST_AT, entry_code())):
        both[at - STARTER_AT:at - STARTER_AT + len(data)] = data
    return bytes(both)


def lay_starter(image, starter):
    """The starter twice, and the two words."""
    place = starter_place(starter)
    if REHEARSAL in place:
        sys.exit(f'{starter}: built with from-ram, which does not read the flash')
    image[STARTER_AT:SPARE_END] = place + place
    for at, new in ((ENTRY_FLASH, JUMP), (COUNT_AT, COUNT)):
        if not can_clear(image[at:at + 4], new):
            sys.exit(f'0x{at:06x} cannot be written without an erase')
        image[at:at + 4] = new


def can_clear(old, new):
    return not any(n & ~o for n, o in zip(new, old))


def bare(path):
    """The program's file as it goes into the flash: without its picture, which only the Applications page shows, from a card."""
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


def verify(image, program=None, starter=STARTER):
    """What is wrong with an image; nothing if it is good."""
    before = stock()
    if len(image) != SIZE:
        return [f'{len(image)} bytes, not {SIZE}']
    wrong = []
    expected = bytearray(before[:SPARE_END])
    lay_starter(expected, starter)
    if image[:SPARE_END] != expected:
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
        used = len(starter_blob(starter))
        print(f'program at 0x{PROGRAM_AT:06x}: build {build}, {size} bytes of {PROGRAM_END - PROGRAM_AT}, RAM up to 0x{end:08x}; starter {used} bytes of {sum(b - a for a, b in PARTS)}')
    except (program_file.Refused, ValueError) as why:
        wrong.append(f'no program at 0x{PROGRAM_AT:06x}: {why}')
    return wrong


# One write to the flash: ('erase', sector) or ('program', address, bytes), a program staying within one page of 256 bytes.
def sector_writes(data, at):
    pages = [(page, bytes(data[page:page + 256])) for page in range(at, at + SECTOR, 256)]
    return [('erase', at)] + [('program', page, piece) for page, piece in pages if piece != b'\xff' * 256]


def steps(before, image):
    """Every write, in order, as (part, write), as the installer makes them. Over a flash whose jump is not ours yet, the parts `spare`, `entry` and
    `jump` are the moment when nothing starts."""
    ours = before[ENTRY_FLASH:ENTRY_FLASH + 4] == JUMP
    if ours and image[ENTRY_AT:ENTRY_END] != before[ENTRY_AT:ENTRY_END]:
        sys.exit('the sector that starts the camera, 0x012000, differs: it is never written again')
    out, done = [], bytearray(before)

    def add(part, *writes):
        for write in writes:
            out.append((part, write))
            apply(done, write)

    def sectors(part, start, end):
        for at in range(start, end, SECTOR):
            if image[at:at + SECTOR] != done[at:at + SECTOR]:
                add(part, *sector_writes(image, at))

    def word(part, at):
        if image[at:at + 4] != done[at:at + 4]:
            add(part, ('program', at, bytes(image[at:at + 4])))

    sectors('program', PROGRAM_AT, PROGRAM_END)
    sectors('spare', STARTER_END, SPARE_END)
    if not ours:
        sectors('entry', ENTRY_AT, ENTRY_END)
        word('jump', ENTRY_FLASH)
    sectors('starter', STARTER_AT, STARTER_END)
    word('header', COUNT_AT)
    if done != image:
        sys.exit(f'more than our layout differs between the two: 0x{next(i for i in range(SIZE) if done[i] != image[i]):06x}')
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
    random = Random(at)
    every = range(1, 2 ** len(falling) - 1)
    for which in every if len(falling) < 5 else random.sample(every, 12):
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
    """What the installer (rust-sdk/flashwrite) carries: "VPI5"; how many sectors of the program and of the starter; the checksums of the three
    first stock sectors; the sectors, each with its address; a checksum of all that. The starter's second copy is not in it twice."""
    if image[STARTER_AT:STARTER_END] != image[STARTER_END:SPARE_END] or image[FIRST_AT:FIRST_AT + len(entry_code())] != entry_code():
        sys.exit('not an image of ours')
    size = max(p[1] + p[4] for p in (program_file.PHDR.unpack_from(image, PROGRAM_AT + 52 + 32 * n) for n in range(program_file.EHDR.unpack_from(image, PROGRAM_AT)[10])))
    program = list(range(PROGRAM_AT, PROGRAM_AT + size, SECTOR))
    starter = list(range(STARTER_AT, STARTER_END, SECTOR))
    before = stock()
    out = b'VPI5' + len(program).to_bytes(4, 'little') + len(starter).to_bytes(4, 'little')
    out += b''.join(zlib.crc32(before[at:at + SECTOR]).to_bytes(4, 'little') for at in range(0, STARTER_AT, SECTOR))
    out += b''.join(at.to_bytes(4, 'little') + image[at:at + SECTOR] for at in program + starter)
    return out + zlib.crc32(out).to_bytes(4, 'little')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--starter', type=Path)
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('build')
    p.add_argument('program', type=Path)
    p.add_argument('out', type=Path)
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
        starter = args.starter or STARTER
        image = make(args.program, starter, args.base.read_bytes() if args.base else stock())
        wrong = verify(image, args.program, starter)
        if wrong:
            sys.exit('\n'.join(wrong))
        args.out.write_bytes(image)
    elif args.command == 'stock':
        packer = zlib.compressobj(9, zlib.DEFLATED, -15)
        args.out.write_bytes(packer.compress(stock()[:SETTINGS]) + packer.flush())
    elif args.command == 'payload':
        args.out.write_bytes(payload(args.image.read_bytes()))
    elif args.command == 'verify':
        wrong = verify(args.image.read_bytes(), args.program, args.starter or STARTER)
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
