#!/usr/bin/env python3
"""Make a FAT32 card image for the emulator's invented SD card (vpcemu --sd), with no mkfs.fat or mtools.

    python3 mkfat32.py card.img APPS/PD1000.APX=path/to/pd1000.apx APPS/AUTOBOOT.TXT=@PD1000.APX
    python3 mkfat32.py --list card.img          # print the files of an image (8.3 names), e.g. after --sd-out

A source starting with @ is the literal text that follows (a newline is added). A name that is not 8.3 in
capitals also gets a long name, and a short one ending in ~1, ~2... --list prints the short names only. Directories are made as needed. The volume starts at sector 2048 behind an MBR (partition type 0x0c), as on a
card formatted by a computer (--start N to move it); --no-mbr puts it at sector 0. One sector per cluster, so 64 MiB (the default) gives
about 130,000 clusters, which FatFs counts as FAT32 (more than 65,525).
"""
import argparse
import struct
import sys
from pathlib import Path

SECTOR = 512


def short_name(name: str) -> bytes:
    name = name.upper()
    base, _, ext = name.partition('.')
    if not base or len(base) > 8 or len(ext) > 3 or '.' in ext or any(c in ' "*+,/:;<=>?[\\]|' for c in name):
        raise SystemExit(f'{name}: not an 8.3 name')
    return base.ljust(8).encode() + ext.ljust(3).encode()


def entries_for(name: str, taken: set) -> tuple:
    """(the long name's entries, in the order of the folder, and the short name) for a file or folder; `taken`: the short names there."""
    try:
        short = short_name(name)
        if name == name.upper() and short not in taken:
            taken.add(short)
            return b'', short
    except SystemExit:
        pass
    base, _, ext = name.upper().lstrip('.').rpartition('.') if '.' in name.lstrip('.') else (name.upper().lstrip('.'), '', '')
    base, ext = (''.join(c for c in part if c.isascii() and (c.isalnum() or c in '_-')) for part in (base, ext))
    for n in range(1, 1000):
        tail = f'~{n}'
        short = (base[:8 - len(tail)] + tail).ljust(8).encode() + ext[:3].ljust(3).encode()
        if short not in taken:
            break
    taken.add(short)
    return long_entries(name, short), short


def long_entries(name: str, short: bytes) -> bytes:
    total = 0
    for c in short:
        total = ((total & 1) << 7) + (total >> 1) + c & 0xff
    units = name.encode('utf-16-le', 'surrogatepass')
    count = -(-len(units) // 26)
    if len(units) % 26:
        units += b'\0\0'
    units = units.ljust(26 * count, b'\xff')
    out = b''
    for n in range(count, 0, -1):
        part = units[26 * (n - 1):26 * n]
        out += bytes([n | (0x40 if n == count else 0)]) + part[:10] + bytes([0x0f, 0, total]) + part[10:22] + b'\0\0' + part[22:]
    return out


def entry(name11: bytes, attr: int, cluster: int, size: int) -> bytes:
    date = ((2026 - 1980) << 9) | (12 << 5) | 21
    return struct.pack('<11sBBBHHHHHHHI', name11, attr, 0, 0, 0, date, date, cluster >> 16, 0, date, cluster & 0xffff, size)


def make(out: Path, files: dict, size_mib: int, mbr: bool, first: int = 2048):
    total = size_mib * 1024 * 1024 // SECTOR
    start = first if mbr else 0
    sectors = total - start
    reserved, spc = 32, 1
    fatsz = 1
    while True:
        clusters = (sectors - reserved - 2 * fatsz) // spc
        need = ((clusters + 2) * 4 + SECTOR - 1) // SECTOR
        if need <= fatsz:
            break  # (taking the larger size when the two oscillate: a few spare FAT entries)
        fatsz = need
    if clusters <= 65525:
        raise SystemExit('too small for FAT32: give --size-mib 40 or more')
    image = bytearray(total * SECTOR)
    data_start = start + reserved + 2 * fatsz
    fat = [0x0ffffff8, 0x0fffffff]
    clusters_data = {}

    def alloc(data: bytes) -> int:
        n = max(1, (len(data) + SECTOR * spc - 1) // (SECTOR * spc))
        first = len(fat)
        if first + n - 2 > clusters:
            raise SystemExit('image full')
        for k in range(n):
            fat.append(first + k + 1 if k < n - 1 else 0x0fffffff)
        clusters_data[first] = data
        return first

    # tree: dict name -> dict (directory) or bytes (file)
    tree = {}
    for path, data in files.items():
        parts = [p for p in path.replace('\\', '/').split('/') if p]
        node = tree
        for p in parts[:-1]:
            node = node.setdefault(p, {})
            if not isinstance(node, dict):
                raise SystemExit(f'{path}: {p} is a file')
        node[parts[-1]] = data

    def write_dir(node: dict, own: int, parent: int) -> None:
        # own: this directory's first cluster (already allocated by the caller, placeholder data), 0 for none
        entries = b''
        if own != 2:
            entries += entry(b'.          ', 0x10, own, 0) + entry(b'..         ', 0x10, 0 if parent == 2 else parent, 0)
        else:
            entries += entry(b'VPCEMU SD  ', 0x08, 0, 0)  # volume label
        taken = set()
        for name, value in node.items():
            long, short = entries_for(name, taken)
            entries += long
            if isinstance(value, dict):
                n = max(1, (sum(1 + -(-len(k) // 13) for k in value) + 2 + 1) * 32 // (SECTOR * spc) + 1)
                first = alloc(bytes(n * SECTOR * spc))
                write_dir(value, first, own)
                entries += entry(short, 0x10, first, 0)
            else:
                first = alloc(value) if value else 0
                entries += entry(short, 0x20, first, len(value))
        if len(entries) > len(clusters_data[own]):
            raise SystemExit('directory too big for its clusters')
        clusters_data[own] = entries + bytes(len(clusters_data[own]) - len(entries))

    root = alloc(bytes(SECTOR * spc))
    assert root == 2
    write_dir(tree, 2, 0)

    for first, data in clusters_data.items():
        o = (data_start + (first - 2) * spc) * SECTOR
        image[o:o + len(data)] = data
    fat_bytes = b''.join(struct.pack('<I', v) for v in fat)
    for k in range(2):
        o = (start + reserved + k * fatsz) * SECTOR
        image[o:o + len(fat_bytes)] = fat_bytes
    # boot sector, FSInfo, backups
    vbr = bytearray(SECTOR)
    vbr[0:3] = b'\xeb\x58\x90'
    vbr[3:11] = b'MSWIN4.1'
    struct.pack_into('<HBHBHHBHHHII', vbr, 11, SECTOR, spc, reserved, 2, 0, 0, 0xf8, 0, 63, 255, start, sectors)
    struct.pack_into('<IHHIHH12sBBBI11s8s', vbr, 36, fatsz, 0, 0, 2, 1, 6, bytes(12), 0x80, 0, 0x29, 0x56504345,
                     b'VPCEMU SD  ', b'FAT32   ')
    vbr[510:512] = b'\x55\xaa'
    info = bytearray(SECTOR)
    struct.pack_into('<I', info, 0, 0x41615252)
    struct.pack_into('<III', info, 484, 0x61417272, clusters - (len(fat) - 2), len(fat))
    struct.pack_into('<I', info, 508, 0xaa550000)
    for base in (0, 6):
        image[(start + base) * SECTOR:(start + base + 1) * SECTOR] = vbr
        image[(start + base + 1) * SECTOR:(start + base + 2) * SECTOR] = info
    if mbr:
        struct.pack_into('<B3sB3sII', image, 446, 0, b'\x00\x02\x00', 0x0c, b'\xfe\xff\xff', start, sectors)
        image[510:512] = b'\x55\xaa'
    out.write_bytes(image)
    print(f'{out}: {size_mib} MiB, FAT32 volume at sector {start}, {clusters} clusters, {len(files)} files')


def listing(path: Path):
    image = path.read_bytes()
    start = 0
    if image[510:512] == b'\x55\xaa' and image[0] != 0xeb and image[450] in (0x0b, 0x0c):
        start = struct.unpack_from('<I', image, 454)[0]
    b = start * SECTOR
    bps, spc, reserved, nfats = struct.unpack_from('<HBHB', image, b + 11)
    fatsz, = struct.unpack_from('<I', image, b + 36)
    rootclus, = struct.unpack_from('<I', image, b + 44)
    fat_o = b + reserved * bps
    data = b + (reserved + nfats * fatsz) * bps

    def chain(c):
        while 2 <= c < 0x0ffffff8:
            yield c
            c = struct.unpack_from('<I', image, fat_o + 4 * c)[0] & 0x0fffffff

    def read(c):
        return b''.join(image[data + (k - 2) * spc * bps:data + (k - 1) * spc * bps] for k in chain(c))

    def walk(c, prefix):
        d = read(c)
        for o in range(0, len(d), 32):
            e = d[o:o + 32]
            if e[0] == 0:
                break
            if e[0] == 0xe5 or e[11] == 0x0f or e[11] & 0x08:
                continue
            name = e[0:8].decode(errors='replace').rstrip()
            ext = e[8:11].decode(errors='replace').rstrip()
            full = name + ('.' + ext if ext else '')
            if full in ('.', '..'):
                continue
            first = struct.unpack_from('<H', e, 20)[0] << 16 | struct.unpack_from('<H', e, 26)[0]
            size = struct.unpack_from('<I', e, 28)[0]
            if e[11] & 0x10:
                print(f'{prefix}{full}/')
                walk(first, prefix + full + '/')
            else:
                content = read(first)[:size] if first else b''
                print(f'{prefix}{full} {size}' + (f' {content!r}' if size <= 64 else ''))

    walk(rootclus, '')


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('image', type=Path)
    parser.add_argument('files', nargs='*', help='NAME_IN_IMAGE=HOST_FILE or NAME_IN_IMAGE=@text')
    parser.add_argument('--size-mib', type=int, default=64)
    parser.add_argument('--no-mbr', action='store_true')
    parser.add_argument('--start', type=int, default=2048, help='first sector of the partition (default 2048)')
    parser.add_argument('--list', action='store_true', help='list the files of an existing image instead')
    args = parser.parse_args()
    if args.list:
        listing(args.image)
        return
    files = {}
    for item in args.files:
        name, sep, source = item.partition('=')
        if not sep:
            sys.exit(f'{item}: NAME=SOURCE expected')
        files[name] = (source[1:] + '\n').encode() if source.startswith('@') else Path(source).read_bytes()
    make(args.image, files, args.size_mib, not args.no_mbr, args.start)


if __name__ == '__main__':
    main()
