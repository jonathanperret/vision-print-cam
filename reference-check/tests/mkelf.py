#!/usr/bin/env python3
"""Pack the three flat pieces into the ELF of docs/hardware/soc/programs.md, "A file for a program"."""
import struct, sys, zlib

def pack(pieces, entry, out):
    pieces = [(a, d) for a, d in sorted(pieces) if d]
    nph = 1 + len(pieces)
    note_off = 52 + 32 * nph
    note_len = 12 + 8 + 48
    body, phs, pos = b"", [], 512
    for addr, data in pieces:
        while pos % 512 != addr % 512:
            pos += 1
        phs.append((1, pos, addr, addr, len(data), len(data), 7, 512))
        pos += len(data)
    hdr = b"\x7fELF\x01\x01\x01" + bytes(9) + struct.pack("<HHIIIIIHHHHHH",
        2, 92, 1, entry, 52, 0, 0, 52, 32, nph, 0, 0, 0)
    ph = struct.pack("<8I", 4, note_off, 0, 0, note_len, note_len, 4, 4)
    ph += b"".join(struct.pack("<8I", *p) for p in phs)
    note = struct.pack("<III", 6, 48, 1) + b"VPCAM\0\0\0"
    desc = struct.pack("<I16s24s", 1, b"vision-211646", b"reference-check")
    head = hdr + ph + note + desc
    crc = zlib.crc32(head)
    for _, d in pieces:
        crc = zlib.crc32(d, crc)
    f = bytearray(head + struct.pack("<I", crc))
    assert len(f) <= 512
    for p, (_, d) in zip(phs, pieces):
        f += bytes(p[1] - len(f)) + d
    open(out, "wb").write(f)

if __name__ == "__main__":
    b = sys.argv[1]
    read = lambda n: open(f"{b}.{n}", "rb").read()
    pack([(0x02000000, read("code")), (0x02010000, read("words")), (0x02020000, read("bytes"))],
         int(sys.argv[2], 16), f"{b}.elf")
