#!/usr/bin/env python3
"""Makes and checks a whole 2 MiB flash image that starts one of our programs: the stock flash, our starter (rust-sdk/flashboot), the
program deflated at 0x083000, and one of two ways into the starter. What is ours lies in the sectors of the stock photo frames
(0x083000..0x0e3000), which are lost; the last 48 KB of them are for the way into the starter:

  jump    (default) the first instruction of the stock entry (0x2618) becomes a jump to the starter at 0x52618: bits only cleared;
          what the starter lies over is kept at 0x0d7000, so that the starter can give the stock firmware (M at power-on)
  header  two words of the header name the starter at 0x0d7000 in place of the stock application, which stays as it is

Files only: nothing here talks to the camera or writes its flash.

    cargo vpc build flashboot camera-app
    python3 tools/flash_image.py [--switch header] [--no-stock] build rust-sdk/camera-app/build/camera.elf OUT.bin
    python3 tools/flash_image.py verify OUT.bin [PROGRAM.elf]
    python3 tools/flash_image.py plan OUT.bin [--restore]          the writes, in order: to put it on, or to bring the stock flash back
    python3 tools/flash_image.py cuts OUT.bin FOLDER [--restore]   the flash as it is after each point where the writing can stop

The same inputs give the same image. Why this layout: re/flash-replacement.md."""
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
VPC = ROOT / 'tools' / 'vpc' / 'target' / 'release' / 'vpc'     # its packer is better than zlib's
STOCK_SHA256 = '10a80f9bdc0a1333d26387b8885d9f05381e58f366f6cab7aa3cb02969e7987c'
SIZE, SECTOR = 0x200000, 0x1000
STOCK_ENTRY, OWN_AT = 0x02000418, 0x02380000     # where the bootstrap goes; where the starter runs
ENTRY_FLASH = 0x2618                             # STOCK_ENTRY's place in the flash
# The stock photo frames' whole sectors (assets 1 to 15, 0x82ad0..0xe31e9), which the owner gives up. The packed program has them from the
# first; the last 48 KB hold what the way into the starter needs, or are the program's too with --no-stock and the jump.
FRAMES_AT, FRAMES_END = 0x083000, 0x0e3000
EXTRA_AT = 0x0d7000
PROGRAM_AT = FRAMES_AT                               # as in rust-sdk/flashboot/src/main.rs
SETTINGS = 0x1f8000                                  # from here: the settings and the album
PROGRAM_TOP, UNPACKED_MOST = 0x02280000, 0x100000    # a program's memory ends here; its file unpacks into what follows
# jump: stock code that a power-on does not run, and its end (seen in the emulator)
JUMP_CODE_AT, JUMP_END = 0x52618, 0x5e000
JUMP = ((JUMP_CODE_AT - ENTRY_FLASH) // 4).to_bytes(4, 'little')                  # `l.j`
# header: the frames' last sectors, loaded to 0x02000000 and entered at STOCK_ENTRY
HEADER_BASE, HEADER_END = EXTRA_AT, FRAMES_END
HEADER_CODE_AT = HEADER_BASE + (STOCK_ENTRY - 0x02000000)
# jump: a copy of the twelve sectors under the starter, so that the starter can give the stock firmware whole (not with --no-stock)
DISPLACED_AT, DISPLACED_END, COPY_AT = 0x52000, 0x5e000, EXTRA_AT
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


def laid_out(starter, switch, keep_stock=True):
    """The stock flash with the starter in it and the way into it; with `keep_stock`, what the starter needs to give the stock firmware."""
    image = bytearray(stock())
    head = starter_bytes(starter)
    if b'FLASHBOOT: rehearsal' in head:
        sys.exit(f'{starter}: built with from-ram, which does not read the flash')
    at, end = (JUMP_CODE_AT, JUMP_END) if switch == 'jump' else (HEADER_CODE_AT, HEADER_END)
    if at + len(head) > end:
        sys.exit(f'{starter}: too big for its place')
    image[at:at + len(head)] = head
    if switch == 'jump' and keep_stock:       # what M needs
        if not DISPLACED_AT <= at <= at + len(head) <= DISPLACED_END:
            sys.exit(f'{starter}: outside the sectors that are kept a copy of')
        image[COPY_AT:COPY_AT + DISPLACED_END - DISPLACED_AT] = stock()[DISPLACED_AT:DISPLACED_END]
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


def packed(blob):
    """The program as it lies in the flash."""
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


def program_end(switch, keep_stock):
    """Where the packed program must end: the image is refused rather than have it go further."""
    return EXTRA_AT if switch == 'header' or keep_stock else FRAMES_END


def keeps_stock(image):
    """Whether the image holds what M needs: always in a header image, whose stock application is untouched."""
    return switch_of(image) == 'header' or image[COPY_AT:COPY_AT + DISPLACED_END - DISPLACED_AT] == stock()[DISPLACED_AT:DISPLACED_END]


def program_in(image):
    """The program's file as the starter would unpack it, or None."""
    head = image[PROGRAM_AT:PROGRAM_AT + 12]
    size, unpacked = int.from_bytes(head[4:8], 'little'), int.from_bytes(head[8:], 'little')
    if head[:4] != b'PACK' or size > FRAMES_END - PROGRAM_AT - 12:
        return None
    try:
        blob = zlib.decompress(image[PROGRAM_AT + 12:PROGRAM_AT + 12 + size], -15)
    except zlib.error:
        return None
    return blob if len(blob) == unpacked else None


def bare(path):
    """The program's file as it goes into the flash: without its picture, which only the launcher shows, from a card."""
    blob = Path(path).read_bytes()
    board, build, entry, pieces = program_file.load(path)
    return program_file.build(entry, program_file.EHDR.unpack_from(blob)[7], [(*piece, 7) for piece in pieces], build, board)


def make(program, starter, switch, keep_stock=True):
    image = laid_out(starter, switch, keep_stock)
    blob = bare(program)
    _, _, _, pieces = program_file.load(program)
    data = packed(blob)
    there = program_end(switch, keep_stock) - PROGRAM_AT
    if len(data) > there or len(blob) > UNPACKED_MOST:
        sys.exit(f'{program}: {len(data)} bytes packed where there are {there}, {len(blob)} unpacked where there are {UNPACKED_MOST}: no image')
    if any(address + memory > PROGRAM_TOP for address, _, memory in pieces):
        sys.exit(f'{program}: uses memory from 0x{PROGRAM_TOP:08x} on, where it is unpacked')
    image[PROGRAM_AT:PROGRAM_AT + len(data)] = data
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
    switch = switch_of(image)
    entry = ENTRY_FLASH & ~(SECTOR - 1)
    others = [s for s in sectors if s != 0 and not (switch == 'jump' and s == entry)]
    out = []

    def add(part, writes):
        out.extend((part, w) for w in writes)

    if restore:
        # Without a header only what a start needs is put back: the entry's sector if it was changed, and sector 0. The rest after.
        add('no-header', [ZERO_MAGIC])
        if switch == 'jump':
            add('no-header', sector_writes(before, entry))
        add('no-header', header_sector(before))
        for s in others:
            add('after', sector_writes(before, s))
        return out
    for s in others:
        add('before', sector_writes(image, s))
    if switch == 'jump':
        add('jump', [('program', ENTRY_FLASH, JUMP)])
    else:
        add('switch', [ZERO_MAGIC] + header_sector(image))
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
    keep_stock = keeps_stock(image)
    end_of_program = program_end(switch, keep_stock)
    expected = laid_out(starter, switch, keep_stock)
    expected[PROGRAM_AT:end_of_program] = image[PROGRAM_AT:end_of_program]
    if image != expected:
        wrong.append(f'outside the program, the image is not the stock flash with the starter and the {switch} into it')
    blob = program_in(image)
    if blob is None:
        return wrong + [f'no program at 0x{PROGRAM_AT:06x}']
    used = PROGRAM_AT + 12 + int.from_bytes(image[PROGRAM_AT + 4:PROGRAM_AT + 8], 'little')
    if used > end_of_program or image[used:end_of_program] != before[used:end_of_program]:
        wrong.append('something after the program differs from the stock flash')
    try:
        _, build, _, pieces = program_file.parse(blob)
        end = max(address + memory for address, _, memory in pieces)
        if end > PROGRAM_TOP:
            wrong.append('the program uses the memory it is unpacked in')
        print(f'{switch}; program at 0x{PROGRAM_AT:06x}: build {build}, {len(blob)} bytes packed into {used - PROGRAM_AT} of {end_of_program - PROGRAM_AT}, {end_of_program - used} left, stock firmware {"kept" if keep_stock else "given up"}, RAM up to 0x{end:08x}')
    except program_file.Refused as why:
        wrong.append(f'no program at 0x{PROGRAM_AT:06x}: {why}')
    if program and blob != bare(program):
        wrong.append(f'the program is not {program}')
    return wrong


def payload(image, rescue):
    """What the installer (rust-sdk/flashwrite) carries: the sectors to write in its order, the checksum of every stock sector, and the
    sectors of the small program that takes the place of the first ones while an update is written."""
    before = stock()
    if switch_of(image) != 'jump' or not keeps_stock(image):
        sys.exit('the installer writes the `jump` layout with the copy for M, and no other')
    blob = program_in(image)
    if blob is None:
        sys.exit('no program in that image')
    used = PROGRAM_AT + 12 + int.from_bytes(image[PROGRAM_AT + 4:PROGRAM_AT + 8], 'little')
    differs = lambda at: image[at:at + SECTOR] != before[at:at + SECTOR]
    sectors = list(range(PROGRAM_AT, (used + SECTOR - 1) & ~(SECTOR - 1), SECTOR))
    sectors += range(COPY_AT, COPY_AT + DISPLACED_END - DISPLACED_AT, SECTOR)
    sectors += [at for at in range(DISPLACED_AT, DISPLACED_END, SECTOR) if differs(at)]
    small = packed(bare(rescue))
    small += b'\xff' * (-len(small) % SECTOR)
    meanwhile = [(PROGRAM_AT + n, small[n:n + SECTOR]) for n in range(0, len(small), SECTOR)]
    if used - PROGRAM_AT < len(small):
        sys.exit('the program is smaller than what stands in for it')
    out = b'VPI2' + len(sectors).to_bytes(4, 'little') + len(meanwhile).to_bytes(4, 'little')
    out += b''.join(zlib.crc32(before[at:at + SECTOR]).to_bytes(4, 'little') for at in range(0, SETTINGS, SECTOR))
    out += b''.join(at.to_bytes(4, 'little') + data for at, data in [(at, image[at:at + SECTOR]) for at in sectors] + meanwhile)
    return out + zlib.crc32(out).to_bytes(4, 'little')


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
    parser.add_argument('--no-stock', action='store_true', help='for build: no copy for M, more room for the program (with a starter built without stock-mode)')
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('build')
    p.add_argument('program', type=Path)
    p.add_argument('out', type=Path)
    p = commands.add_parser('payload')
    p.add_argument('image', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--rescue', type=Path, default=ROOT / 'rust-sdk' / 'flashwrite' / 'build' / 'rescue.elf')
    p = commands.add_parser('stock')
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
        image = make(args.program, args.starter, args.switch, not args.no_stock)
        wrong = verify(image, args.program, args.starter)
        if wrong:
            sys.exit('\n'.join(wrong))
        args.out.write_bytes(image)
        before = stock()
        sectors = sum(image[at:at + SECTOR] != before[at:at + SECTOR] for at in range(0, SIZE, SECTOR))
        print(f'{args.out}: {sectors} sectors differ from the stock flash, sha256 {hashlib.sha256(image).hexdigest()}')
        return
    if args.command == 'stock':
        packer = zlib.compressobj(9, zlib.DEFLATED, -15)
        args.out.write_bytes(packer.compress(stock()[:SETTINGS]) + packer.flush())
        return
    image = args.image.read_bytes()
    if args.command == 'payload':
        args.out.write_bytes(payload(image, args.rescue))
        return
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
