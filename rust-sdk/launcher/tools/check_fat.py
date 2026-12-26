#!/usr/bin/env python3
"""Tests of the kernel's code for FAT and programs (../kernel/src/fat.rs, app.rs, elf.rs) on this computer, over card images made here. Host only.

    python3 tools/check_fat.py [FOLDER]      where to put the images (default: build/cards)
"""
import random
import struct
import subprocess
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / 'tools'))
import program_file  # noqa: E402
from card_image import Card, entry, long_entries  # noqa: E402

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE.parent / 'build/cards'
HOST = OUT / 'host'
random.seed(1)
problems = 0


def run(image, *what):
    r = subprocess.run([HOST, image, *what], capture_output=True, timeout=60)
    return r.stdout if r.returncode == 0 else r.stdout.decode().strip() if r.returncode == 3 else 'CRASH ' + r.stderr.decode()[-300:]


def expect(what, got, wanted):
    global problems
    ok = got == wanted
    problems += not ok
    print(f'{"ok     " if ok else "PROBLEM"} {what}' + ('' if ok else f': {got!r:.300} instead of {wanted!r:.300}'))


def names(image, folder='APPS', column=0):
    r = run(image, 'list', folder)
    return r if isinstance(r, str) else [line.split('\t')[column] for line in r.decode().split('\n')[:-1]]


def noise(n):
    return random.randbytes(n)


def files():
    for label, options in [('FAT32', {}), ('FAT32, 8 sectors a cluster', dict(spc=8)), ('FAT32 without a partition table', dict(mbr=False)),
                           ('FAT16', dict(bits=16)), ('FAT16, 4 sectors a cluster', dict(bits=16, spc=4)), ('FAT32 in pieces', dict(scatter=True)),
                           ('FAT32 in pieces, 4 sectors a cluster', dict(scatter=True, spc=4)), ('FAT16 in pieces', dict(bits=16, scatter=True, spc=2))]:
        card = Card(**options)
        apps, step = card.add(card.root, 'APPS'), 512 * card.spc
        contents = {'ONE.BIN': noise(1), 'SECTOR.BIN': noise(512), 'CLUSTER.BIN': noise(step), 'THREE.BIN': noise(3 * step),
                    'OVER.BIN': noise(3 * step + 1), 'UNDER.BIN': noise(3 * step - 1), 'BIG.BIN': noise(300000), 'EMPTY.BIN': b''}
        for name, data in contents.items():
            card.add(apps, name, data)
        for n in range(40):
            card.add(apps, f'F{n}.TXT', b'%d' % n)      # more than one sector of entries, and than one cluster of one sector
        image = card.save(OUT / 'files.img')
        expect(f'{label}: list', names(image), list(contents) + [f'F{n}.TXT' for n in range(40)])
        expect(f'{label}: contents', [run(image, 'read', 'apps', name) == data for name, data in contents.items()], [True] * len(contents))
        expect(f'{label}: missing file, missing folder', (run(image, 'read', 'APPS', 'NO.BIN'), run(image, 'list', 'NO')), ('NotFound',) * 2)
    card = Card(bits=16, clusters=65524)
    card.add(card.add(card.root, 'APPS'), 'A.BIN', b'a')
    expect('FAT16 with the most clusters it can have', run(card.save(OUT / 'most16.img'), 'read', 'APPS', 'A.BIN'), b'a')
    card = Card(bits=32, clusters=65525)
    data = noise(65500 * 512)
    card.add(card.add(card.root, 'APPS'), 'A.BIN', data)
    expect('FAT32 with the fewest, a file up to its last clusters', run(card.save(OUT / 'fewest32.img'), 'read', 'APPS', 'A.BIN') == data, True)


def refused():
    card = Card(bits=12)
    card.add(card.root, 'APPS')
    expect('FAT12', names(card.save(OUT / 'fat12.img')), 'NoFilesystem')
    image = bytearray(1 << 20)                           # exFAT: the fields FAT has are zero, and this is all the reader looks at
    image[0:11] = b'\xeb\x76\x90EXFAT   '
    struct.pack_into('<QQIIIII', image, 64, 0, 2048, 24, 8, 32, 200, 4)
    image[108:112] = bytes([9, 0, 1, 0x80])
    image[510:512] = b'\x55\xaa'
    path = OUT / 'exfat.img'
    path.write_bytes(image)
    expect('exFAT', names(path), 'NoFilesystem')
    table = bytearray(512)
    struct.pack_into('<B3sB3sII', table, 446, 0, b'\0\2\0', 7, b'\xfe\xff\xff', 1, 2047)
    table[510:512] = b'\x55\xaa'
    path.write_bytes(table + image)
    expect('exFAT in a partition', names(path), 'NoFilesystem')
    path.write_bytes(bytes(1 << 20))
    expect('blank card', names(path), 'NoFilesystem')
    card = Card()
    card.add(card.root, 'APPS')
    good = card.save(OUT / 'boot.img').read_bytes()
    at = card.start * 512
    for what, offset, value in [('no sectors per cluster', 13, b'\0'), ('three sectors per cluster', 13, b'\3'), ('no reserved sector', 14, b'\0\0'),
                                ('no table', 16, b'\0'), ('nine tables', 16, b'\x09'), ('larger than the card', 32, b'\xff\xff\xff\xff'),
                                ('a size of nothing', 32, bytes(4)), ('tables larger than the volume', 36, b'\xff\xff\xff\xff'),
                                ('tables too small', 36, b'\1\0\0\0'), ('root folder outside', 44, b'\xff\xff\xff\x0f'), ('root folder 0', 44, bytes(4))]:
        path.write_bytes(good[:at + offset] + value + good[at + offset + len(value):])
        expect(f'boot sector: {what}', names(path), 'NoFilesystem')


def chains():
    def broken(target, value):
        card = Card()
        apps = card.add(card.root, 'APPS')
        first = card.add(apps, 'A.BIN', noise(5000))
        for n in range(20):
            card.add(apps, f'F{n}.TXT', b'x')

        def damage(card):
            chain = list(card.chain(first if target == 'file' else apps))
            card.fat[chain[-2 if target == 'file' else 0]] = {'itself': chain[0]}.get(value, value)
        return card.save(OUT / 'chain.img', damage)
    for what, value in [('ends early', 0x0fffffff), ('goes to a free cluster', 0), ('goes to cluster 1', 1), ('goes outside', 70000), ('bad cluster', 0x0ffffff7)]:
        expect(f'file whose chain {what}', run(broken('file', value), 'read', 'APPS', 'A.BIN'), 'Damaged')
    for what, value in [('goes to a free cluster', 0), ('goes outside', 70000), ('goes round', 'itself')]:
        expect(f'folder whose chain {what}', names(broken('folder', value)), 'Damaged')
    card = Card()
    apps = card.add(card.root, 'APPS')
    card.folders[apps] += entry(b'LOST    BIN', 0x20, 70000, 10) + entry(b'NONE    BIN', 0x20, 0, 10)
    image = card.save(OUT / 'chain.img')
    expect('file that starts outside, or nowhere', (run(image, 'read', 'APPS', 'LOST.BIN'), run(image, 'read', 'APPS', 'NONE.BIN')), ('Damaged',) * 2)


def long_names():
    wanted = ['A.elf', 'exactly13.elf', 'a name of exactly 26.apx__', 'A long name in several parts, with spaces.elf', 'Éléphant à la plage.elf',
              '日本語のプログラム.elf', 'Camera 📷 two.elf', 'x' * 251 + '.elf', 'Long name one.elf', 'Long name two.elf', '.demo.elf', '._Demo.elf', 'SHORT.ELF']
    assert len(wanted[1]) == 13 and len(wanted[2]) == 26
    for options in ({}, dict(bits=16), dict(spc=4, scatter=True)):
        card = Card(**options)
        apps = card.add(card.root, 'Apps')
        for n, name in enumerate(wanted):
            card.add(apps, name, b'%d' % n)
        image = card.save(OUT / 'long.img')
        label = f'long names, FAT{card.bits}, {card.spc} sectors a cluster'
        expect(f'{label}: list', names(image), wanted)
        expect(f'{label}: opened by it', [run(image, 'read', 'aPPS', w) for w in wanted], [b'%d' % n for n in range(len(wanted))])
        shorts = names(image, column=1)
        expect(f'{label}: opened by the short name', [run(image, 'read', 'APPS', w.lower()) for w in shorts], [b'%d' % n for n in range(len(wanted))])
    expect('short names that differ by ~1 and ~2', shorts[8:10], ['LONGNA~1.ELF', 'LONGNA~2.ELF'])
    expect('case of A to Z ignored, not of é', (run(image, 'read', 'APPS', 'LONG NAME TWO.ELF'), run(image, 'read', 'APPS', 'éléphant à la plage.elf')), (b'9', 'NotFound'))

    def raw(what, wanted, *entries, before=0):
        """`before` other entries first, to choose where in the sector these fall."""
        card = Card()
        apps = card.add(card.root, 'APPS')
        for n in range(before):
            card.folders[apps] += entry(b'\xe5ILL       ', 0x20, 0, 0)
        card.folders[apps] += b''.join(entries)
        expect(f'long names: {what}', names(card.save(OUT / 'raw.img')), wanted)
        return card
    short, name = b'ANAMEO~1ELF', 'A name of three parts, no less.elf'
    file, long = entry(short, 0x20, 0, 0), long_entries(name, short)
    three, two, one = long[:32], long[32:64], long[64:]
    other = entry(b'OTHER   ELF', 0x20, 0, 0)
    for before in range(9, 15):        # with . and .., the 16 entries of a sector, which is also the cluster, end inside the name
        raw(f'across two clusters, {14 - before} entries before the end', [name], long, file, before=before)
    raw('wrong checksum', ['ANAMEO~1.ELF'], long_entries(name, b'ANAMEO~2ELF'), file)
    raw('one part of another name', ['ANAMEO~1.ELF'], three, long_entries(name, b'ANAMEO~2ELF')[32:64], one, file)
    raw('no last part', ['ANAMEO~1.ELF'], two, one, file)
    raw('no middle part', ['ANAMEO~1.ELF'], three, one, file)
    raw('no first part', ['ANAMEO~1.ELF'], three, two, file)
    raw('parts in the wrong order', ['ANAMEO~1.ELF'], three, one, two, file)
    raw('parts left by a deleted file', ['OTHER.ELF'], long, b'\xe5' + file[1:], other)
    raw('deleted parts', ['ANAMEO~1.ELF'], b'\xe5' + three[1:], b'\xe5' + two[1:], b'\xe5' + one[1:], file)
    raw('a deleted part in the middle', ['ANAMEO~1.ELF'], three, b'\xe5' + two[1:], one, file)
    raw('parts left alone, then another long name', ['OTHER.ELF', name], three, two, other, long, file)
    raw('a name begun twice', [name], three, two, long, file)
    raw('a part numbered 0, 21 or 63', ['ANAMEO~1.ELF'] * 3, *(bytes([0x40 | n]) + one[1:] + file for n in (0, 21, 63)))
    raw('an end in a part that is not the last', ['ANAMEO~1.ELF'], three, two[:1] + bytes(10) + two[11:], one, file)
    raw('20 parts, 260 letters', ['ANAMEO~1.ELF'], long_entries('y' * 260, short), file)
    raw('half a surrogate pair', ['a\ufffdb\ufffd.elf'], long_entries('a\ud83db\udcf7.elf', short), file)
    raw('small letters noted by Windows', ['demo.ELF', 'DEMO.elf', 'demo.elf'], *(entry(b'DEMO    ELF', 0x20, 0, 0)[:12] + bytes([c]) + bytes(19) for c in (8, 16, 24)))
    raw('no extension, a letter beyond ASCII', ['README', '\ufffdT.TXT'], entry(b'README     ', 0x20, 0, 0), entry(b'\x90T      TXT', 0x20, 0, 0))
    raw('volume label', ['OTHER.ELF'], long, entry(b'LABEL      ', 8, 0, 0), other)


def in_ram(data):
    """The 4 MB of RAM a program should give, by the other reader of the format (tools/program_file.py)."""
    ram = bytearray(b'\x5a' * (4 << 20))
    for address, contents, memory in program_file.parse(data)[3]:
        at = address - program_file.RAM_BASE
        ram[at:at + memory] = contents.ljust(memory, b'\0')
    return bytes(ram)


def programs():
    found = [*HERE.parents[2].glob('rust-sdk/*/build/*.elf'), HERE.parents[2] / 'doom/image/build/doom.elf']
    paths = [p for p in sorted(found) if p.name != 'launcher.elf' and not p.name.endswith('-linked.elf')]
    for scatter in (False, True):
        card = Card(scatter=scatter)
        apps = card.add(card.root, 'APPS')
        for p in paths:
            card.add(apps, p.name, p.read_bytes())
        image = card.save(OUT / 'programs.img')
        for p in paths:
            expect(f'{p.name}{", in pieces" * scatter}: in RAM', run(image, 'load', 'APPS', p.name) == in_ram(p.read_bytes()), True)

    ram, end, stack, code = 0x02000000, 0x02400000, 0x023e9000, noise(3004)

    def elf(*pieces, entry_at=None, board='vision-211646'):
        pieces = [(a, c, len(c) if m is None else m, 7) for a, c, m in pieces]
        return program_file.build(pieces[0][0] if entry_at is None else entry_at, 1, pieces, 'test', board)

    def patched(data, *words, crc=True):
        """`words`: (offset, value). The checksum is made right again: only the words are wrong."""
        data = bytearray(data)
        note = 52 + 32 * (struct.unpack_from('<H', data, 44)[0] & 15)
        sizes = [struct.unpack_from('<2I', data, 52 + 32 * n + 4 * k) for n in range(1, (note - 52) // 32) for k in (1,)]
        lengths = [struct.unpack_from('<I', data, 52 + 32 * n + 16)[0] for n in range(1, (note - 52) // 32)]
        for at, value in words:
            struct.pack_into('<I', data, at, value)
        if crc:
            total = zlib.crc32(data[:note + 64])
            for (offset, _), length in zip(sizes, lengths):
                total = zlib.crc32(data[offset:offset + length], total)
            struct.pack_into('<I', data, note + 64, total)
        return bytes(data)
    low = elf((0x02080000, code, 5000))
    two = elf((0x02080000, code, 5000), (0x02090000, code, None))
    # The words of the first piece's program header, of the second's, and of the note of a file with one piece.
    P, Q, N = 84, 116, 116
    OFFSET, ADDRESS, PHYSICAL, SIZE, MEMORY = 4, 8, 12, 16, 20
    offset = struct.unpack_from('<I', low, P + OFFSET)[0]
    pictured = program_file.build(0x02080000, 1, [(0x02080000, code, 5000, 7), (0x02090000, code, 3004, 7)], 'test', picture=noise(program_file.THUMBNAIL_BYTES))
    eight = [(0x02080000 + 8192 * n, noise(64), 64, 7) for n in range(8)]
    good = [('one piece', low), ('with a thumbnail', pictured), ('8 pieces and a thumbnail', program_file.build(0x02080000, 1, eight, 'test', picture=noise(program_file.THUMBNAIL_BYTES))),
            ('the thumbnail changed', pictured[:9000] + b'x' + pictured[9001:]), ('odd lengths', elf((0x02080000, noise(3001), 4999), (0x02090000, noise(1), 2))),
            ('something after the end', low + noise(2000)),
            ('all of the RAM below the stack', elf((ram, code, stack - ram))),
            ('up to the stack', elf((ram + 4, code, None), (stack - 512, noise(512), None))),
            ('8 pieces that share sectors, in RAM and in the file', elf(*((0x02080000 + 100 * n, noise(60 + n), 100 if n < 7 else 90) for n in range(8)))),
            ('pieces next to each other, at any address', elf((0x02080000, noise(1001), 1001), (0x020803e9, noise(777), 779), (0x020806f4, noise(3), None))),
            ('a piece with nothing in the file', elf((0x02080000, code, None), (0x02090001, b'', 7001))),
            ('unused bytes between the pieces changed', two[:offset + 3010] + b'x' + two[offset + 3011:])]
    bad = [('variables one byte into the stack', elf((0x02080000, code, None), (stack - 512, noise(512), 513)), 'KernelMemory'),
           ('all of it in the stack', elf((0x02080000, code, None), (0x023f0000, noise(512), None)), 'KernelMemory'),
           ('all of it in the kernel', elf((0x02080000, code, None), (0x023ff000, noise(512), None)), 'KernelMemory'),
           ('one byte changed', low[:2000] + bytes([low[2000] ^ 1]) + low[2001:], 'Damaged'), ('cut short', low[:-600], 'Damaged'),
           ('one byte short', low[:-1], 'Damaged'), ('only the headers', low[:N + 68], 'Damaged'), ('half a note', low[:N + 40], 'NotOurs'),
           ('only the ELF header', low[:52], 'NotOurs'), ('less than a header', low[:51], 'Format'), ('empty', b'', 'Format'),
           ('something else', noise(3000), 'Format'), ('text', b'hello\n', 'Format'),
           ('build ID changed', patched(low, (N + 40, 0x41414141), crc=False), 'Damaged'),
           ('for a PC', patched(low, (16, 62 << 16 | 2)), 'Format'), ('big endian', patched(low, (4, 0x00010201)), 'Format'),
           ('an object file', patched(low, (16, 92 << 16 | 1)), 'Format'),
           ('another format version', patched(low, (N + 20, 2)), 'NotOurs'), ('another note', patched(low, (N + 12, 0x00554e47)), 'NotOurs'),
           ('another camera', elf((0x02080000, code, None), board='silvergear'), 'OtherBoard'),
           ('a longer board name', elf((0x02080000, code, None), board='vision-2116467'), 'OtherBoard'),
           ('9 pieces', elf(*((0x02080000 + 8192 * n, noise(64), None) for n in range(9))), 'NotOurs'),
           ('65535 pieces', patched(low, (44, 0xffff)), 'NotOurs'), ('no piece', patched(low, (44, 1), crc=False), 'NotOurs'),
           ('starts in cleared memory', elf((0x02080000, code, 5000), entry_at=0x02080fa0), 'Damaged'),
           ('starts outside', elf((0x02080000, code, None), entry_at=0x02070000), 'Damaged'),
           ('starts at an odd address', elf((0x02080000, code, None), entry_at=0x02080002), 'Damaged'),
           ('pieces that overlap', elf((0x02080000, code, None), (0x02080800, code, None)), 'Damaged'),
           ('variables over the next piece', elf((0x02080000, code, 0x10001), (0x02090000, code, None)), 'Damaged'),
           ('pieces in the wrong order', patched(two, (P + ADDRESS, 0x020a0000), (P + PHYSICAL, 0x020a0000), (24, 0x020a0000)), 'Damaged'),
           ('pieces that share their data', patched(two, (Q + OFFSET, offset)), 'Damaged'),
           ('below the RAM', elf((ram - 512, code, None)), 'Damaged'), ('beyond the RAM', elf((end, noise(4), None)), 'Damaged'),
           ('one byte beyond the RAM', elf((end - 512, noise(512), 513)), 'Damaged'),
           ('in the on-chip RAM', elf((0x2000, code, None)), 'Damaged'),
           ('no memory', patched(low, (P + SIZE, 0), (P + MEMORY, 0)), 'Damaged'),
           ('more data than memory', patched(low, (P + MEMORY, 3000)), 'Damaged'),
           ('file and address unequal modulo 512', patched(low, (P + ADDRESS, 0x02080004), (P + PHYSICAL, 0x02080004)), 'Damaged'),
           ('another physical address', patched(low, (P + PHYSICAL, 0x02070000)), 'Damaged'),
           ('dynamic linking', patched(low, (P, 2)), 'Damaged')]
    for field in OFFSET, ADDRESS, SIZE, MEMORY:
        bad += [(f'{value:#x} in field {field}', patched(low, (P + field, value)), 'Damaged') for value in (0, 0x7ffffe00, 0x80000000, 0xfffffe00, 0xffffffff)
                if not (field == SIZE and value == 0)]
    launcher = HERE.parent / 'build/launcher.elf'
    bad += [('the launcher itself', launcher.read_bytes(), 'KernelMemory')] if launcher.exists() else []
    bad += [('the launcher as linked, not stripped', p.read_bytes(), 'NotOurs') for p in HERE.parent.glob('build/launcher-linked.elf')]

    def reader(data):
        try:
            return in_ram(data)
        except program_file.Refused:
            return 'refused'
    card = Card(scatter=True)
    apps = card.add(card.root, 'APPS')
    for n, (_, data, *_) in enumerate(good + bad):
        card.add(apps, f'{n}.elf', data)
    image = card.save(OUT / 'programs.img')
    for n, (what, data, *error) in enumerate(good + bad):
        got = run(image, 'load', 'APPS', f'{n}.elf')
        expect(f'program: {what}', got if isinstance(got, str) else 'loaded' if got == in_ram(data) else 'wrong contents', *(error or ['loaded']))
        # The other reader refuses the same files, but for the launcher's memory, which is not its business.
        if error != ['KernelMemory']:
            expect(f'program_file.py: {what}', reader(data) == 'refused', bool(error))

    # Damage anywhere in the headers: refused, never a crash.
    card = Card()
    apps = card.add(card.root, 'APPS')
    size = 52 + 32 * 3 + 68
    for n in range(300):
        words = [(4 * random.randrange(size // 4 - 1), random.choice((0, 1, 512, 0x7fffffff, 0x80000000, 0xffffffff, random.getrandbits(32)))) for _ in range(random.randrange(1, 4))]
        try:
            data = patched(two, *words, crc=n % 3 != 0)
        except struct.error:
            data = two[:n]
        card.add(apps, f'{n}.elf', data)
    image = card.save(OUT / 'programs.img')
    files = {}
    for n in range(300):
        got = run(image, 'load', 'APPS', f'{n}.elf')
        files[n] = got if isinstance(got, str) else 'loaded'
    expect('300 files with damaged headers: no crash', [n for n, got in files.items() if got.startswith('CRASH')], [])


def way_back():
    """The launcher's own file, loaded by the kernel that stayed in RAM: its piece for the kernel is compared, not loaded."""
    launcher = HERE.parent / 'build/launcher.elf'
    # The launcher's build.rs has it written in its own output folder, whose name changes (tools/vpc/src/kernel.rs): the last one built.
    kernels = sorted((HERE.parents[1] / 'target').glob('*/*/build/vpc-launcher*/**/out/kernel.bin'), key=lambda p: p.stat().st_mtime)
    if not kernels:
        sys.exit('PROBLEM  no kernel.bin in rust-sdk/target: build the launcher first (vpc build launcher)')
    kernel = kernels[-1]
    good, running = launcher.read_bytes(), OUT / 'kernel.bin'
    _, build, entry, pieces = program_file.parse(good)
    menu, own = ([p for p in pieces if (p[0] >= 0x023f9000) == there] for there in (False, True))
    expect('the launcher: one piece for the kernel, the one of this build', [(a, c) for a, c, _ in own], [(0x023f9000, kernel.read_bytes())])

    def built(*pieces):
        return program_file.build(entry, 1, [(*p, 7) for p in pieces], build)
    other = bytearray(own[0][1])
    other[5000] ^= 1
    middle = len(good) // 2
    cases = [('of this build', good, 'loaded'), ('another menu, the same kernel', built((menu[0][0], menu[0][1][:-4] + b'menu', menu[0][2]), *menu[1:], *own), 'loaded'),
             ('another kernel', built(*menu, (own[0][0], bytes(other), own[0][2])), 'Damaged'),
             ('no kernel', built(*menu), 'KernelMemory'), ('a kernel elsewhere', built(*menu, (own[0][0] + 512, *own[0][1:])), 'KernelMemory'),
             ('a menu with a byte changed', good[:middle] + bytes([good[middle] ^ 1]) + good[middle + 1:], 'Damaged'),
             ('cut short', good[:-3000], 'Damaged'), ('empty', b'', 'Format'), ('a program', (HERE.parents[2] / 'rust-sdk/example/build/hello.elf').read_bytes(), 'KernelMemory')]
    for scatter in (False, True):
        card = Card(scatter=scatter)
        apps = card.add(card.root, 'APPS')
        for n, (_, data, _) in enumerate(cases):
            card.add(apps, f'{n}.elf', data)
        image = card.save(OUT / 'programs.img')
        for n, (what, data, wanted) in enumerate(cases):
            # What is in RAM where the kernel is, its variables included, must stay as it is.
            running.write_bytes(own[0][1] + b'\xa5' * (0x7000 - len(own[0][1])))
            got = run(image, 'menu', 'APPS', f'{n}.elf', str(running))
            if not isinstance(got, str):
                ram = bytearray(in_ram(data))
                ram[0x3f9000:] = running.read_bytes()
                got = 'loaded' if got == ram else 'wrong contents'
            expect(f'way back{", in pieces" * scatter}: {what}', got, wanted)


OUT.mkdir(parents=True, exist_ok=True)
subprocess.run(['rustc', '--edition', '2024', '-O', '-C', 'overflow-checks=on', '-A', 'dead_code', '-A', 'static_mut_refs', '--cfg', 'feature="kernel"',
                '-o', HOST, HERE.parent / 'kernel/host.rs'], check=True)
files()
refused()
chains()
long_names()
programs()
way_back()
for image in OUT.glob('*.img'):
    image.unlink()
print('problems: ' + (str(problems) if problems else 'none'))
sys.exit(problems != 0)
