#!/usr/bin/env python3
"""The file our programs are kept and started in, NAME.elf: makes it from what the linker wrote, checks it, shows it. Host only.

    python3 tools/program_file.py pack LINKED.elf NAME.elf --build-id ID [--free SECTION ...] [--data ADDRESS:FILE ...] [--thumbnail PICTURE]
    python3 tools/program_file.py thumbnail NAME.elf PICTURE       puts a picture in, or another one, and changes nothing else
    python3 tools/program_file.py show NAME.elf

It is an ordinary ELF file (32 bits, little endian, OpenRISC, ET_EXEC) without symbols or debug information, and:

  - it begins with the ELF header (52 bytes), the program headers right after it, and right after them one note, the PT_NOTE of the first
    program header. All that is in the first 512 bytes;
  - the other program headers, 1 to 8, are PT_LOAD: the pieces to put in RAM, by rising address and by rising place in the file, without
    overlap. p_filesz bytes come from the file, the rest up to p_memsz is cleared. p_paddr is p_vaddr. Nothing else is loaded or cleared: a
    program finds anything at all in the rest of the RAM, its stack included;
  - a piece's place in the file and its address are equal modulo 512, so that whole sectors of a memory card go straight to their place;
  - e_entry is in the file's part of a piece.

The note: name "VPCAM", type 1, and 48 bytes: format version (1), board (16 bytes, zeros after the name), build ID (24, the same), CRC-32.
The CRC-32 (zlib's) is of all the bytes before it, that is from the start of the file to the build ID, then of the p_filesz bytes of each
piece in order. What is between the pieces is in no checksum, and what starts a program does not read it.

A program can have a picture, which the launcher shows in its list: a section named ".thumbnail", 96 x 72 pixels in the screen's own NV21 (6912 bytes
of luma, then 3456 of chroma, V before U, full range BT.601), 10368 bytes. The table of sections, their names and the picture are between the note
and the first piece, all in the first 11264 bytes. PICTURE is any file Pillow reads; it is needed for this only.

Who reads it: the launcher's kernel and the emulator (both with rust-sdk/launcher/kernel/src/elf.rs), and load() below for tools/ramlaunch.py and
re/video/mkcodelaunch.py. A program may use all of the RAM; what else is running then may refuse it: the launcher if a piece covers its kernel
or its stack, the video clip if a piece is outside the frame it is made of."""
import argparse
import struct
import sys
import zlib
from pathlib import Path

BOARD = 'vision-211646'
RAM_BASE, RAM_END = 0x02000000, 0x02400000
IDENT = b'\x7fELF\x01\x01\x01' + bytes(9)
EHDR, PHDR = struct.Struct('<16sHHIIIIIHHHHHH'), struct.Struct('<8I')
NOTE = struct.Struct('<3I8sI16s24sI')
ET_EXEC, EM_OPENRISC, PT_LOAD, PT_NOTE = 2, 92, 1, 4
SECTOR, MOST_PIECES = 512, 8
SHDR, SHT_PROGBITS, SHT_STRTAB = struct.Struct('<10I'), 1, 3
THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT = 96, 72
THUMBNAIL_BYTES = THUMBNAIL_WIDTH * THUMBNAIL_HEIGHT * 3 // 2
FRONT = 22 * SECTOR             # what the launcher reads to find the picture
# Sections without contents that a program fills before it reads them, or does not mind finding anything in: not cleared for it.
FREE = {'.heap', '.stack', '.noinit', '.screen_buffer', '.jpeg_buffer', '.large_buffer', '.display_dma'}


class Refused(Exception):
    pass


def parse(blob):
    """Check the whole file; return its board, build ID, entry point and pieces [(address, contents, bytes in RAM)]."""
    if len(blob) < EHDR.size or blob[:16] != IDENT:
        raise Refused('not an ELF file for the camera')
    _, kind, machine, version, entry, phoff, _, _, ehsize, phentsize, count, _, _, _ = EHDR.unpack_from(blob)
    if (kind, machine, version, ehsize) != (ET_EXEC, EM_OPENRISC, 1, EHDR.size):
        raise Refused('not an ELF file for the camera')
    note_at = EHDR.size + PHDR.size * count
    start = note_at + NOTE.size
    if phoff != EHDR.size or phentsize != PHDR.size or not 2 <= count <= 1 + MOST_PIECES or len(blob) < start:
        raise Refused('an ELF file, but not made by program_file.py: no note')
    headers = [PHDR.unpack_from(blob, EHDR.size + PHDR.size * i) for i in range(count)]
    name_size, size, note, name, form, board, build, crc = NOTE.unpack_from(blob, note_at)
    if headers[0][:2] != (PT_NOTE, note_at) or headers[0][4] != NOTE.size or (name_size, size, note, name) != (6, 48, 1, b'VPCAM\0\0\0'):
        raise Refused('an ELF file, but not made by program_file.py: no note')
    if form != 1:
        raise Refused(f'format version {form}, not 1')
    board, build = (text.rstrip(b'\0').decode('ascii', 'replace') for text in (board, build))
    if board != BOARD:
        raise Refused(f'made for board {board!r}, not {BOARD}')
    check, free, data, pieces, entered = zlib.crc32(blob[:start - 4]), RAM_BASE, start, [], False
    for kind, offset, address, physical, size, memory, _, _ in headers[1:]:
        if kind != PT_LOAD or address != physical or not free <= address < RAM_END or not 0 < memory <= RAM_END - address or size > memory \
                or not data <= offset <= len(blob) or size > len(blob) - offset or (offset - address) % SECTOR:
            raise Refused(f'damaged: the piece at 0x{address:08x} has an impossible place')
        contents = blob[offset:offset + size]
        check = zlib.crc32(contents, check)
        free, data = address + memory, offset + size
        entered |= address <= entry < address + size
        pieces.append((address, contents, memory))
    if check != crc:
        raise Refused('damaged: wrong checksum')
    if entry % 4 or not entered:
        raise Refused('damaged: the entry point is outside the program')
    return board, build, entry, pieces


def load(path):
    """What parse() gives, or the end of the script with the reason."""
    try:
        return parse(Path(path).read_bytes())
    except Refused as why:
        sys.exit(f'{path}: {why}')


def nv21(path):
    """A picture file as the bytes of a thumbnail."""
    from PIL import Image
    size = THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT
    with Image.open(path) as picture:
        rgb = picture.convert('RGB').resize(size, Image.Resampling.LANCZOS).tobytes()
    luma, sums = bytearray(), [[0, 0] for _ in range(size[0] * size[1] // 4)]
    for n in range(size[0] * size[1]):
        r, g, b = rgb[3 * n:3 * n + 3]
        luma.append(77 * r + 150 * g + 29 * b >> 8)         # as Rgb::yuv in rust-sdk/apx/src/display.rs
        block = sums[n // size[0] // 2 * (size[0] // 2) + n % size[0] // 2]
        block[0] += min(255, (128 * r - 107 * g - 21 * b >> 8) + 128)
        block[1] += min(255, (-43 * r - 85 * g + 128 * b >> 8) + 128)
    return bytes(luma) + bytes(c // 4 for block in sums for c in block)


def thumbnail(blob):
    """The picture in a file that parse() accepts, or None."""
    at, entry_size, count, names = struct.unpack_from('<I', blob, 32)[0], *struct.unpack_from('<3H', blob, 46)
    if not at or entry_size != SHDR.size or names >= count or at + SHDR.size * count > len(blob):
        return None
    sections = [SHDR.unpack_from(blob, at + SHDR.size * n) for n in range(count)]
    for name, kind, _, _, offset, size, *_ in sections:
        if kind == SHT_PROGBITS and blob[sections[names][4] + name:].startswith(b'.thumbnail\0') and size == THUMBNAIL_BYTES and offset + size <= len(blob):
            return blob[offset:offset + size]
    return None


def build(entry, flags, pieces, build_id, board=BOARD, picture=None):
    """The file, from its pieces [(address, contents, bytes in RAM, PF_ flags)] and the bytes of its thumbnail."""
    pieces = sorted(pieces)
    note_at = EHDR.size + PHDR.size * (1 + len(pieces))
    end = note_at + NOTE.size
    headers, body, table = [PHDR.pack(PT_NOTE, note_at, 0, 0, NOTE.size, NOTE.size, 4, 4)], b'', (0, 0, 0, 0)
    if picture:
        names = b'\0.thumbnail\0.shstrtab\0'.ljust(24, b'\0')
        names_at = end + 3 * SHDR.size
        body = bytes(SHDR.size) + SHDR.pack(1, SHT_PROGBITS, 0, 0, names_at + len(names), len(picture), 0, 0, 4, 0) \
            + SHDR.pack(12, SHT_STRTAB, 0, 0, names_at, len(names), 0, 0, 1, 0) + names + picture
        table = (end, SHDR.size, 3, 2)
        assert end + len(body) <= FRONT
    for address, contents, memory, access in pieces:
        offset = end + len(body)
        offset += (address - offset) % SECTOR
        body = body.ljust(offset - end, b'\0') + contents
        headers.append(PHDR.pack(PT_LOAD, offset, address, address, len(contents), memory, access, SECTOR))
    head = EHDR.pack(IDENT, ET_EXEC, EM_OPENRISC, 1, entry, EHDR.size, table[0], flags, EHDR.size, PHDR.size, len(headers), *table[1:]) + b''.join(headers)
    head += NOTE.pack(6, 48, 1, b'VPCAM', 1, board.encode(), build_id.encode(), 0)[:-4]
    crc = zlib.crc32(head)
    for _, contents, _, _ in pieces:
        crc = zlib.crc32(contents, crc)
    return head + struct.pack('<I', crc) + body


def put_thumbnail(path, picture):
    blob = path.read_bytes()
    board, build_id, entry, pieces = parse(blob)
    flags = EHDR.unpack_from(blob)[7]
    access = [PHDR.unpack_from(blob, EHDR.size + PHDR.size * (1 + n))[6] for n in range(len(pieces))]
    new = build(entry, flags, [(*piece, a) for piece, a in zip(pieces, access)], build_id, board, nv21(picture))
    assert parse(new) == (board, build_id, entry, pieces)
    path.write_bytes(new)


def pack(linked, out, build_id, free=(), data=(), picture=None):
    from elftools.elf.elffile import ELFFile
    unused, pieces = FREE | set(free), []
    with linked.open('rb') as stream:
        elf = ELFFile(stream)
        entry, flags = elf['e_entry'], elf['e_flags']
        # a section that runs elsewhere than where it is loaded: the file has it where it is loaded, the program moves it itself
        moved = [(p['p_vaddr'], p['p_memsz'], p['p_paddr'] - p['p_vaddr']) for p in elf.iter_segments() if p['p_type'] == 'PT_LOAD' and p['p_paddr'] != p['p_vaddr']]

        def loaded(s):
            return s['sh_addr'] + next((by for at, size, by in moved if at <= s['sh_addr'] < at + size), 0)
        sections = sorted((s for s in elf.iter_sections() if s['sh_flags'] & 2 and s['sh_size']), key=loaded)
        for s in sections:
            empty, address, size = s['sh_type'] == 'SHT_NOBITS', loaded(s), s['sh_size']
            if empty and s.name in unused:
                continue
            access = 4 | (s['sh_flags'] & 1) << 1 | s['sh_flags'] >> 2 & 1
            last = pieces[-1] if pieces else None
            # The same piece as the section before, but for the few bytes of an alignment. Nothing of the file can follow cleared bytes.
            if last and address - (last[0] + last[2]) < 64 and (empty or last[2] == len(last[1])):
                if not empty:
                    last[1] = last[1].ljust(address - last[0], b'\0') + s.data()
                last[2], last[3] = address + size - last[0], last[3] | access
            else:
                pieces.append([address, b'' if empty else s.data(), size, access])
    for item in data:
        address, _, name = item.partition(':')
        contents = Path(name).read_bytes()
        pieces.append([int(address, 0), contents, len(contents), 4])
    blob = build(entry, flags, pieces, build_id, picture=picture and nv21(picture))
    parse(blob)
    Path(out).write_bytes(blob)


def show(path):
    board, build_id, entry, pieces = load(path)
    blob = Path(path).read_bytes()
    print(f'{path}: {len(blob)} bytes, board {board}, build {build_id}, entry 0x{entry:08x}' + ', thumbnail' * (thumbnail(blob) is not None))
    for address, contents, memory in pieces:
        print(f'  0x{address:08x}..0x{address + memory:08x}  {len(contents)} bytes' + (f', then {memory - len(contents)} cleared' if memory > len(contents) else ''))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('pack')
    p.add_argument('linked', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--build-id', required=True)
    p.add_argument('--free', nargs='*', default=[], metavar='SECTION', help='more sections that need not be cleared')
    p.add_argument('--data', nargs='*', default=[], metavar='ADDRESS:FILE', help='one more piece, from a file')
    p.add_argument('--thumbnail', type=Path, metavar='PICTURE')
    p = commands.add_parser('thumbnail')
    p.add_argument('file', type=Path)
    p.add_argument('picture', type=Path)
    commands.add_parser('show').add_argument('file', type=Path)
    args = parser.parse_args()
    if args.command == 'pack':
        try:
            pack(args.linked, args.out, args.build_id, args.free, args.data, args.thumbnail)
        except Refused as why:
            sys.exit(f'{args.out} not written: {why}')
        show(args.out)
    elif args.command == 'thumbnail':
        try:
            put_thumbnail(args.file, args.picture)
        except Refused as why:
            sys.exit(f'{args.file} not changed: {why}')
        show(args.file)
    else:
        show(args.file)


if __name__ == '__main__':
    main()
