#!/usr/bin/env python3
"""A 2 MiB flash (or card) image as docs/hardware/soc/boot.md "The header" describes it."""
import struct, sys
out, hdrcode, stage, main = sys.argv[1], *[open(f, "rb").read() for f in sys.argv[2:5]]
STAGE_SECTORS, FIRST = 16, 17
assert len(hdrcode) <= 108 * 4 and len(stage) <= STAGE_SECTORS * 512
main += bytes(-len(main) % 512)
h = bytearray(512)
struct.pack_into("<HH4s", h, 0, 0, 2, b"BLDR")
h[9], h[10] = 1, 0x05
struct.pack_into("<IIII", h, 0x20, 0x02000000, FIRST, len(main) // 512, 0x02000000)
h[0x38:0x40] = bytes([0x00, 0x08, 0x00, 0x00, 0x0f, 0xc0, 0x13, 0x03])
struct.pack_into("<III", h, 0x40, 5, 0x00080010, 0x00000203)
h[0x4c:0x4c + len(hdrcode)] = hdrcode
h[0x1fe:0x200] = b"\x55\xaa"
img = bytearray(b"\xff" * 0x200000)
img[0:512] = h
img[512:512 * FIRST] = stage + bytes(STAGE_SECTORS * 512 - len(stage))
img[512 * FIRST:512 * FIRST + len(main)] = main
open(out, "wb").write(img)
