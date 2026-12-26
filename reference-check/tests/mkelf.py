#!/usr/bin/env python3
"""Make a program file in the convention of docs/hardware/soc/programs.md, "A file
for a program", from the raw pieces build.sh produces.

    mkelf.py NAME ORIGIN OUT.elf

Pieces (each a raw file in build/, byte-reversed where the page says):
    NAME.code.bin   at ORIGIN
    NAME.words.bin  at ORIGIN+0x2000
    NAME.bytes.bin  at ORIGIN+0x2800
Empty pieces are left out. The entry point is NAME's _start, read from its ELF.

What the page says, and what is done here (the page leaves some of it open;
the choices are marked "CHOICE"):
  - ELF32, little endian, machine OpenRISC (92), type executable, no symbols.
  - Right after the ELF header (52 bytes): the program headers, then one note,
    which is the first program header's (PT_NOTE). All in the first 512 bytes.
  - The other program headers (1 to 8) are PT_LOAD: pieces by rising address and
    rising place in the file, no overlap. p_filesz bytes come from the file, the
    rest up to p_memsz is cleared; p_paddr = p_vaddr.
  - A piece's place in the file and its address are equal modulo 512.
  - e_entry lies in the part of a piece that comes from the file.
  - The note: name VPCAM, type 1, 48 bytes: format version (1, four bytes), board
    (16 bytes, "vision-211646" and zeros), build number as text (24 bytes, zeros
    after it), CRC-32 (zlib's). The CRC is of all the bytes from the start of the
    file up to it, then of the p_filesz bytes of each piece in order.
    CHOICE: the name is stored with its NUL (namesz 6, padded to 8), as ELF notes
    are; the CRC is stored little endian, as every number of the page.
"""
import struct
import subprocess
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUILD = HERE / "build"


def piece_files(name, origin):
    pieces = []
    for suffix, off in (("code", 0), ("words", 0x2000), ("bytes", 0x2800)):
        p = BUILD / f"{name}.{suffix}.bin"
        data = p.read_bytes() if p.exists() else b""
        if data:
            pieces.append((origin + off, data))
    return pieces


def entry_of(name):
    out = subprocess.run(["or1k-elf-readelf", "-h", str(BUILD / f"{name}.elf")],
                         capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        if "Entry point" in line:
            return int(line.split()[-1], 16)
    raise SystemExit("no entry point")


def make(name, origin, out):
    pieces = piece_files(name, origin)
    entry = entry_of(name)
    nload = len(pieces)
    assert 1 <= nload <= 8, "1 to 8 PT_LOAD pieces"
    phnum = 1 + nload                                   # the note, then the pieces
    phoff = 52
    note_off = phoff + 32 * phnum
    name_b = b"VPCAM\x00"
    desc = (struct.pack("<I", 1)                         # format version
            + b"vision-211646".ljust(16, b"\x00")        # board
            + b"claude-ref-check".ljust(24, b"\x00")     # build number as text
            )
    note = struct.pack("<III", len(name_b), 48, 1) + name_b.ljust(8, b"\x00")
    assert len(desc) == 44, len(desc)                    # + the CRC = 48 bytes of desc
    note_bytes = note + desc + b"\x00\x00\x00\x00"      # CRC filled in below
    # place the pieces: file offset = vaddr mod 512 + 512 k, after the header
    place = []
    end = note_off + len(note_bytes)
    for vaddr, data in pieces:
        off = (vaddr % 512) + 512 * ((end - (vaddr % 512) + 511) // 512)
        if off < end:
            off += 512
        place.append((off, vaddr, data))
        end = off + len(data)
    # ELF header
    ehdr = (b"\x7fELF" + bytes([1, 1, 1, 0]) + bytes(8)
            + struct.pack("<HHIIIIIHHHHHH", 2, 92, 1, entry, phoff, 0, 0,
                          52, 32, phnum, 40, 0, 0))
    assert len(ehdr) == 52
    phs = struct.pack("<IIIIIIII", 4, note_off, 0, 0, len(note_bytes), len(note_bytes), 4, 4)
    for off, vaddr, data in place:
        phs += struct.pack("<IIIIIIII", 1, off, vaddr, vaddr, len(data), len(data), 7, 512)
    # the file's bytes before the CRC: header, program headers, note up to the CRC
    head = bytearray(ehdr + phs + note + desc)           # everything before the CRC field
    crc = zlib.crc32(bytes(head))
    for _, _, data in place:
        crc = zlib.crc32(data, crc)
    crc &= 0xffffffff
    note_bytes = note + desc + struct.pack("<I", crc)
    # assemble the file
    f = bytearray(end)
    f[0:len(ehdr)] = ehdr
    f[phoff:phoff + len(phs)] = phs
    f[note_off:note_off + len(note_bytes)] = note_bytes
    for off, vaddr, data in place:
        f[off:off + len(data)] = data
    Path(out).write_bytes(bytes(f))
    print(f"{out}: {len(f)} bytes, entry 0x{entry:x}, pieces "
          + ", ".join(f"0x{v:x}+{len(d)} at file 0x{o:x}" for o, v, d in place)
          + f", note CRC 0x{crc:08x}")
    assert note_off + len(note_bytes) <= 512 or place[0][0] >= 512


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    make(sys.argv[1], int(sys.argv[2], 16), sys.argv[3])
