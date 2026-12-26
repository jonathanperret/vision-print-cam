#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs, and says how it is written. Three layouts:

  3  (default) as 2, and the starter twice: in 0x003000..0x01e000 and, for when that one is not whole, in 0x01e000..0x039000. The chooser
     (rust-sdk/flashboot/src/chooser.rs) looks which. So the starter can be replaced, one copy after the other.
  2  the first starter that shows a face (rust-sdk/flashboot/installed/flashboot-layout2.elf) in 0x003000..0x01e000 and the program at 0x0e3000, its
     file as it is; the header has the BootROM load the 113 KB that hold the starter, and not the 497 of the stock application.
  1  what the two cameras got first: the starter of rust-sdk/flashboot/installed at 0x052618, the program deflated at 0x083000, a copy of the
     stock code under the starter at 0x0d7000. Made here, as 2 is, to try the change to 3.

In both the stock header and bootstrap (up to 0x2200) start the camera, and the first instruction of the stock application (0x2618) is a jump
to the starter. **Going from 1 to 2 erases nothing that a start needs**: the starter and the program are written where layout 1 has nothing it
uses; then one bit of the jump is cleared, then two bits of the header's number of sectors. **From 2 to 3 neither**: the
chooser is written where the sector of the starter's first instructions is blank; one of them, which does nothing at power-on, then becomes the jump to
it by clearing bits, in steps (TURN) that each do nothing until the last. The settings and the album (from 0x1f8000) stay.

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
INSTALLED2 = INSTALLED.with_name('flashboot-layout2.elf')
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

# layout 3. The sector of the first instructions is never erased. The word at TURN_AT, `l.andi r4,r4,0xfffe`, works on a register that turns off an
# instruction cache that is off at power-on; what it becomes, in this order, each by clearing bits, does as little until the last:
#   l.andi r4,r0,10     (every value between it and the first is an l.andi of r4 or r0, with bit 0 clear)
#   l.lwz  r4,10(r0)    an unaligned load: the CPU skips it (re/cpu.md)
#   l.lwz  r0,10(r0)    the same
#   l.jal  +40          to the chooser
ENTRY_AT, ENTRY_END = 0x012000, 0x013000
TURN_AT = 0x0126bc
TURN = [w.to_bytes(4, 'little') for w in (0xa480000a, 0x8480000a, 0x8400000a, 0x0400000a)]
CHOOSER_AT = 0x0126e4
RECORD_AT = 0x01dff0
SPARE = STARTER_END - STARTER_AT                # the other copy is so much further
SPARE_END = STARTER_END + SPARE

REHEARSAL = b'FLASHBOOT: rehearsal'             # what a starter built with from-ram says (rust-sdk/flashboot/rehearsal.py)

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
    if not first_at:
        return None, bytes(blob)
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


def record(blob):
    """What the chooser checks a starter with."""
    plain = running = 0
    for i in range(0, len(blob), 4):
        plain = plain + int.from_bytes(blob[i:i + 4], 'little') & 0xffffffff
        running = running + plain & 0xffffffff
    return b''.join(n.to_bytes(4, 'little') for n in (int.from_bytes(b'VPCS', 'big'), len(blob), plain, running))


def chooser():
    data, _ = starter_parts(STARTER, 0x02000000 + CHOOSER_AT - LOADED_AT)
    if CHOOSER_AT + len(data) > ENTRY_END:
        sys.exit('the chooser is too big')
    return data


def starter_place(starter):
    """One of the two places of layout 3, with the chooser: 27 sectors."""
    _, blob = starter_parts(starter, 0)
    size = PARTS[0][1] - PARTS[0][0]
    if len(blob) > size + RECORD_AT - PARTS[1][0]:
        sys.exit(f'{starter}: too big for its place')
    first, _ = starter_parts(INSTALLED2, 0x02000000 + FIRST_AT - LOADED_AT)
    both = bytearray(b'\xff' * SPARE)
    for at, data in ((PARTS[0][0], blob[:size]), (PARTS[1][0], blob[size:]), (RECORD_AT, record(blob)), (FIRST_AT, first), (TURN_AT, TURN[-1]), (CHOOSER_AT, chooser())):
        both[at - STARTER_AT:at - STARTER_AT + len(data)] = data
    return bytes(both)


def lay_two(image, starter):
    """Layout 3 over any other: the starter twice, the chooser before it."""
    place = starter_place(starter)
    if REHEARSAL in place:
        sys.exit(f'{starter}: built with from-ram, which does not read the flash')
    image[STARTER_AT:SPARE_END] = place + place
    words(image)


def words(image):
    for at, new in ((ENTRY_FLASH, JUMP), (COUNT_AT, COUNT)):
        if not can_clear(image[at:at + 4], new):
            sys.exit(f'0x{at:06x} cannot be written without an erase')
        image[at:at + 4] = new


def can_clear(old, new):
    return not any(n & ~o for n, o in zip(new, old))


def lay_starter(image, starter):
    pieces = starter_pieces(starter)
    if any(REHEARSAL in data for _, data in pieces):
        sys.exit(f'{starter}: built with from-ram, which does not read the flash')
    image[STARTER_AT:STARTER_END] = b'\xff' * (STARTER_END - STARTER_AT)
    for at, data in pieces:
        image[at:at + len(data)] = data
    words(image)


def bare(path):
    """The program's file as it goes into the flash: without its picture, which only the launcher shows, from a card."""
    blob = Path(path).read_bytes()
    board, build, entry, pieces = program_file.load(path)
    return program_file.build(entry, program_file.EHDR.unpack_from(blob)[7], [(*piece, 7) for piece in pieces], build, board)


def check_top(program, top):
    if any(address + memory > top for address, _, memory in program_file.load(program)[3]):
        sys.exit(f'{program}: uses memory from 0x{top:08x} on, which the starter needs')


def make(program, starter, base, layout=3):
    image = bytearray(base)
    (lay_two if layout == 3 else lay_starter)(image, starter)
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


def verify(image, program=None, starter=STARTER, layout=3):
    """What is wrong with an image of layout 2 or 3; nothing if it is good."""
    before = stock()
    if len(image) != SIZE:
        return [f'{len(image)} bytes, not {SIZE}']
    wrong = []
    end = SPARE_END if layout == 3 else STARTER_END
    expected = bytearray(before[:end])
    (lay_two if layout == 3 else lay_starter)(expected, starter)
    if image[:end] != expected:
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
        used = len(starter_parts(starter, 0)[1])
        print(f'program at 0x{PROGRAM_AT:06x}: build {build}, {size} bytes of {PROGRAM_END - PROGRAM_AT}, RAM up to 0x{end:08x}; starter {used} bytes of {sum(b - a for a, b in PARTS)}')
    except (program_file.Refused, ValueError) as why:
        wrong.append(f'no program at 0x{PROGRAM_AT:06x}: {why}')
    return wrong


# One write to the flash: ('erase', sector) or ('program', address, bytes), a program staying within one page of 256 bytes.
def sector_writes(data, at):
    pages = [(page, bytes(data[page:page + 256])) for page in range(at, at + SECTOR, 256)]
    return [('erase', at)] + [('program', page, piece) for page, piece in pages if piece != b'\xff' * 256]


def steps(before, image):
    """Every write, in order, as (part, write), to layout 3 as the installer makes it."""
    if before[ENTRY_FLASH:ENTRY_FLASH + 4] not in (OLD_JUMP, JUMP):
        sys.exit('the starter goes over code that the stock firmware runs: layout 1 first')
    out, done = [], bytearray(before)

    def add(part, *writes):
        for write in writes:
            out.append((part, write))
            apply(done, write)

    def sectors(part, start, end):
        for at in range(start, end, SECTOR):
            if image[at:at + SECTOR] != done[at:at + SECTOR]:
                add(part, *sector_writes(image, at))

    sectors('program', PROGRAM_AT, PROGRAM_END)
    if before[ENTRY_FLASH:ENTRY_FLASH + 4] == JUMP and image[TURN_AT:TURN_AT + 4] != before[TURN_AT:TURN_AT + 4]:
        add('record', ('program', RECORD_AT, record(starter_parts(INSTALLED2, 0)[1])))
        sectors('spare', STARTER_END, SPARE_END)
        for page in range(ENTRY_AT, ENTRY_END, 256):
            at = max(page, CHOOSER_AT)
            if at < page + 256 and image[at:page + 256] != done[at:page + 256]:
                add('chooser', ('program', at, bytes(image[at:page + 256])))
        for word in TURN:
            add('turn', ('program', TURN_AT, word))
    else:
        sectors('spare', STARTER_END, SPARE_END)
    sectors('starter', STARTER_AT, STARTER_END)
    for part, at in (('jump', ENTRY_FLASH), ('header', COUNT_AT)):
        if image[at:at + 4] != before[at:at + 4]:
            add(part, ('program', at, bytes(image[at:at + 4])))
    if done != image:
        sys.exit(f'more than layout 3 differs between the two: 0x{next(i for i in range(SIZE) if done[i] != image[i]):06x}')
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
        close = part in ('turn', 'jump', 'header')
        ends = erases[part] and write[1] & ~(SECTOR - 1) in (erases[part][0], erases[part][-1]) and (write[0] == 'erase' or write[1] % SECTOR == 0)
        last = n == len(order) or order[n][0] != part
        if close or ends:
            for how, state in cut(flash, write, close):
                keep(f'{n:04}-{part}-{how}', state)
        apply(flash, write)
        if last or part == 'turn':
            keep(f'{n:04}-{part}-done', flash)
    if flash != bytearray(finish):
        sys.exit('the writes do not make the image')
    (folder / 'cuts.txt').write_text('\n'.join(names) + '\n')
    print(f'{len(names)} states in {folder}, of {len(order)} writes')


def payload(image):
    """What the installer (rust-sdk/flashwrite) carries: "VPI4"; how many sectors of the program and of the starter; the record of the starter of
    layout 2; the checksums of the three first stock sectors, and of the twelve that hold the starter of layout 1; the sectors, each with its address;
    a checksum of all that. The starter's second copy is not in it twice."""
    if image[STARTER_AT:STARTER_END] != image[STARTER_END:SPARE_END] or image[CHOOSER_AT:CHOOSER_AT + len(chooser())] != chooser():
        sys.exit('not an image of layout 3')
    size = max(p[1] + p[4] for p in (program_file.PHDR.unpack_from(image, PROGRAM_AT + 52 + 32 * n) for n in range(program_file.EHDR.unpack_from(image, PROGRAM_AT)[10])))
    program = list(range(PROGRAM_AT, PROGRAM_AT + size, SECTOR))
    starter = list(range(STARTER_AT, STARTER_END, SECTOR))
    before, old = stock(), bytearray(stock())
    head = b''.join(starter_parts(INSTALLED, STOCK_ENTRY))
    old[OLD_STARTER_AT:OLD_STARTER_AT + len(head)] = head
    sums = [before[at:at + SECTOR] for at in range(0, STARTER_AT, SECTOR)] + [old[at:at + SECTOR] for at in range(DISPLACED_AT, DISPLACED_END, SECTOR)]
    out = b'VPI4' + len(program).to_bytes(4, 'little') + len(starter).to_bytes(4, 'little') + record(starter_parts(INSTALLED2, 0)[1])
    out += b''.join(zlib.crc32(s).to_bytes(4, 'little') for s in sums)
    out += b''.join(at.to_bytes(4, 'little') + image[at:at + SECTOR] for at in program + starter)
    return out + zlib.crc32(out).to_bytes(4, 'little')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--starter', type=Path)
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('build')
    p.add_argument('program', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--layout', type=int, choices=[1, 2, 3], default=3)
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
        starter = args.starter or (INSTALLED2 if args.layout == 2 else STARTER)
        image = make(args.program, starter, args.base.read_bytes() if args.base else stock(), args.layout)
        wrong = verify(image, args.program, starter, args.layout)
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
