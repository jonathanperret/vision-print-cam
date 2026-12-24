#!/usr/bin/env python3
"""Tests of the kernel's FAT and .APX code (../kernel/src/fat.rs, app.rs) on this computer, over card images made here. Host only.

    python3 tools/check_fat.py [FOLDER]      where to put the images (default: build/cards)
"""
import random
import struct
import subprocess
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
from card_image import Card, entry, long_entries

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
    wanted = ['A.apx', 'exactly13.apx', 'a name of exactly 26.apx__', 'A long name in several parts, with spaces.apx', 'Éléphant à la plage.apx',
              '日本語のプログラム.apx', 'Camera 📷 two.apx', 'x' * 251 + '.apx', 'Long name one.apx', 'Long name two.apx', '.DEMO.APX', '._Demo.apx', 'SHORT.APX']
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
    expect('short names that differ by ~1 and ~2', shorts[8:10], ['LONGNA~1.APX', 'LONGNA~2.APX'])
    expect('case of A to Z ignored, not of é', (run(image, 'read', 'APPS', 'LONG NAME TWO.APX'), run(image, 'read', 'APPS', 'éléphant à la plage.apx')), (b'9', 'NotFound'))

    def raw(what, wanted, *entries, before=0):
        """`before` other entries first, to choose where in the sector these fall."""
        card = Card()
        apps = card.add(card.root, 'APPS')
        for n in range(before):
            card.folders[apps] += entry(b'\xe5ILL       ', 0x20, 0, 0)
        card.folders[apps] += b''.join(entries)
        expect(f'long names: {what}', names(card.save(OUT / 'raw.img')), wanted)
        return card
    short, name = b'ANAMEO~1APX', 'A name of three parts, no less.apx'
    file, long = entry(short, 0x20, 0, 0), long_entries(name, short)
    three, two, one = long[:32], long[32:64], long[64:]
    other = entry(b'OTHER   APX', 0x20, 0, 0)
    for before in range(9, 15):        # with . and .., the 16 entries of a sector, which is also the cluster, end inside the name
        raw(f'across two clusters, {14 - before} entries before the end', [name], long, file, before=before)
    raw('wrong checksum', ['ANAMEO~1.APX'], long_entries(name, b'ANAMEO~2APX'), file)
    raw('one part of another name', ['ANAMEO~1.APX'], three, long_entries(name, b'ANAMEO~2APX')[32:64], one, file)
    raw('no last part', ['ANAMEO~1.APX'], two, one, file)
    raw('no middle part', ['ANAMEO~1.APX'], three, one, file)
    raw('no first part', ['ANAMEO~1.APX'], three, two, file)
    raw('parts in the wrong order', ['ANAMEO~1.APX'], three, one, two, file)
    raw('parts left by a deleted file', ['OTHER.APX'], long, b'\xe5' + file[1:], other)
    raw('deleted parts', ['ANAMEO~1.APX'], b'\xe5' + three[1:], b'\xe5' + two[1:], b'\xe5' + one[1:], file)
    raw('a deleted part in the middle', ['ANAMEO~1.APX'], three, b'\xe5' + two[1:], one, file)
    raw('parts left alone, then another long name', ['OTHER.APX', name], three, two, other, long, file)
    raw('a name begun twice', [name], three, two, long, file)
    raw('a part numbered 0, 21 or 63', ['ANAMEO~1.APX'] * 3, *(bytes([0x40 | n]) + one[1:] + file for n in (0, 21, 63)))
    raw('an end in a part that is not the last', ['ANAMEO~1.APX'], three, two[:1] + bytes(10) + two[11:], one, file)
    raw('20 parts, 260 letters', ['ANAMEO~1.APX'], long_entries('y' * 260, short), file)
    raw('half a surrogate pair', ['a\ufffdb\ufffd.apx'], long_entries('a\ud83db\udcf7.apx', short), file)
    raw('small letters noted by Windows', ['demo.APX', 'DEMO.apx', 'demo.apx'], *(entry(b'DEMO    APX', 0x20, 0, 0)[:12] + bytes([c]) + bytes(19) for c in (8, 16, 24)))
    raw('no extension, a letter beyond ASCII', ['README', '\ufffdT.TXT'], entry(b'README     ', 0x20, 0, 0), entry(b'\x90T      TXT', 0x20, 0, 0))
    raw('volume label', ['OTHER.APX'], long, entry(b'LABEL      ', 8, 0, 0), other)


def programs():
    paths = [p for p in sorted(HERE.parents[2].glob('rust-sdk/*/build/*.APX')) if p.name != 'LAUNCHER.APX'] + [HERE.parents[2] / 'doom/image/DOOM.APX']
    for scatter in (False, True):
        card = Card(scatter=scatter)
        apps = card.add(card.root, 'APPS')
        for p in paths:
            card.add(apps, p.name, p.read_bytes())
        image = card.save(OUT / 'programs.img')
        for p in paths:
            d = p.read_bytes()
            ranges, segments = struct.unpack_from('<2I', d, 16)
            ram = bytearray(b'\x5a' * (4 << 20))
            for n in range(segments):
                address, size, _, _, at = struct.unpack_from('<5I', d, 96 + 8 * ranges + 20 * n)
                ram[address - 0x02000000:address - 0x02000000 + size] = d[at:at + size]
            expect(f'{p.name}{", in pieces" * scatter}: in RAM', run(image, 'apx', 'APPS', p.name) == bytes(ram), True)

    def apx(segments, ranges=((0x02080000, 0x380000),), entry_at=0x02080000, board=b'vision-211646', magic=b'APXA', crc=0, extra=b''):
        head = 96 + 8 * len(ranges) + 20 * len(segments)
        table, data = b''.join(struct.pack('<2I', *r) for r in ranges), b''
        for address, content, memory in segments:
            table += struct.pack('<5I', address, len(content), memory, zlib.crc32(content), head + len(data))
            data += content + bytes(-len(content) % 4)
        fields = struct.pack('<4s5I32s24sI', magic, 1, head, entry_at, len(ranges), len(segments), board, b'test', 1)
        crc ^= zlib.crc32(fields + bytes(12) + table)
        return fields + struct.pack('<3I', crc, 0, 0) + table + data + extra
    code, kernel = noise(3001), 0x023f2000
    good = apx([(0x02080000, code, 3001)])
    cases = [('odd length', good, None), ('something after the end', apx([(0x02080000, code, 3004)], extra=noise(2000)), None),
             ('up to the kernel', apx([(0x02080000, code, 4000), (kernel - 512, noise(512), 512)]), None),
             ('16 segments', apx([(0x02080000 + 256 * n, noise(100 + n), 128) for n in range(16)]), None),
             ('variables one word into the kernel', apx([(0x02080000, code, 4000), (kernel - 512, noise(512), 516)]), 'KernelMemory'),
             ('all of it in the kernel or the stack', apx([(0x02080000, code, 4000), (0x023ff000, noise(512), 512)]), 'KernelMemory'),
             ('one byte changed', good[:2000] + bytes([good[2000] ^ 1]) + good[2001:], 'Damaged'), ('cut short', good[:-600], 'Damaged'),
             ('only the header', good[:200], 'Damaged'), ('less than a header', good[:95], 'Format'), ('empty', b'', 'Format'),
             ('something else', noise(3000), 'Format'), ('header changed', good[:70] + b'x' + good[71:], 'Damaged'),
             ('another camera', apx([(0x02080000, code, 3004)], board=b'silvergear-3222882'), 'OtherBoard'),
             ('starts outside its data', apx([(0x02080000, code, 8000)], entry_at=0x02080fa0), 'Damaged'),
             ('segment outside its ranges', apx([(0x02080000, code, 4000)], ranges=((0x02080000, 2000),)), 'Damaged'),
             ('segments that overlap', apx([(0x02080000, code, 4000), (0x02080f00, code, 4000)]), 'Damaged'),
             ('range below 0x02080000', apx([(0x02080000, code, 4000)], ranges=((0x02000000, 0x100000),)), 'Damaged'),
             ('range beyond the RAM', apx([(0x02080000, code, 4000)], ranges=((0x02080000, 0x380004),)), 'Damaged'),
             ('9 ranges', apx([(0x02080000, code, 4000)], ranges=[(0x02080000 + 8192 * n, 4096) for n in range(9)]), 'Damaged')]
    card = Card(scatter=True)
    apps = card.add(card.root, 'APPS')
    for n, (_, data, _) in enumerate(cases):
        card.add(apps, f'{n}.APX', data)
    launcher = HERE.parent / 'build/LAUNCHER.APX'
    if launcher.exists():
        cases.append(('the launcher itself', None, 'KernelMemory'))
        card.add(apps, f'{len(cases) - 1}.APX', launcher.read_bytes())
    image = card.save(OUT / 'programs.img')
    for n, (what, _, error) in enumerate(cases):
        got = run(image, 'apx', 'APPS', f'{n}.APX')
        expect(f'program: {what}', got if isinstance(got, str) else None, error)


OUT.mkdir(parents=True, exist_ok=True)
subprocess.run(['rustc', '--edition', '2024', '-O', '-C', 'overflow-checks=on', '-A', 'dead_code', '-A', 'static_mut_refs', '--cfg', 'feature="kernel"',
                '-o', HOST, HERE.parent / 'kernel/host.rs'], check=True)
files()
refused()
chains()
long_names()
programs()
for image in OUT.glob('*.img'):
    image.unlink()
print('problems: ' + (str(problems) if problems else 'none'))
sys.exit(problems != 0)
