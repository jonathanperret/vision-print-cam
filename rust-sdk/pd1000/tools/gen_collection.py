#!/usr/bin/env python3
"""A collection of species, as the game keeps it on the card (APPS/pd1000.sav): the format of
core/src/collection.rs, written apart from it. Host only.

    python3 tools/gen_collection.py OUT.sav 5 195     the species 5 and 195
"""
import sys
import zlib


def copy(number, species):
    tag = b'PDID' + bytes([1, number, 0, 237])
    bits = sum(1 << (n - 1) for n in set(species)).to_bytes(30, 'little')
    crc = zlib.crc32(tag + bits).to_bytes(4, 'little')
    return (tag + bits + crc).ljust(504, b'\xff') + tag


if __name__ == '__main__':
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    met = [int(n) for n in sys.argv[2:]]
    if not all(1 <= n <= 237 for n in met):
        sys.exit('species are 1 to 237')
    with open(sys.argv[1], 'wb') as f:
        f.write(copy(0, met) + copy(1, met))
