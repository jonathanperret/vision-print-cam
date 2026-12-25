#!/usr/bin/env python3
"""Makes, from a plain image that the BootROM starts (its header in the first sector: a flash image, or what a card holds), the same one stored
scrambled, as the BootROM reads it back. For the emulator: how the camera starts a program (../../re/bootrom-hidden.md, "How a scrambled program starts").

    scramble.py IN OUT --third WORD     the key's third part in the header (flag bit 1), hex
    scramble.py IN OUT --port WORD      it comes from the port 0x9940, which gives WORD (flag bit 1 clear)
    scramble.py ... --bootstrap         also the sectors that the code in the stock header reads

IN and OUT can be - (standard input and output). Prints the key. Read in the ROM: where the key's parts are (0x1005ec..0x10062c, 0x100c00),
that the sequence starts again at each call of a source's read function and goes on through all the sectors of that call (0x101278, 0x101340,
0x101990). Measured on the camera, for the flash: the sequence. That a card's data goes through it is NOT known."""
import argparse
import struct
import sys

FEEDBACK, NO_KEY = 0xeff43caf, 0x5e0651f1   # 0x1001cc, 0x100c28


def step(k):
    return (k ^ FEEDBACK) >> 1 | 0x80000000 if k & 1 else k >> 1


def scramble(data, k, words):
    """`words`: read by DMA, each word XORed, then a step; else byte by byte, a step, then the XOR."""
    out = bytearray(data)
    if words:
        for i in range(0, len(out), 4):
            struct.pack_into('<I', out, i, struct.unpack_from('<I', out, i)[0] ^ k)
            k = step(k)
    else:
        for i in range(len(out)):
            k = step(k)
            out[i] ^= k & 0xff
    return out


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument('input')
    a.add_argument('output')
    third = a.add_mutually_exclusive_group(required=True)
    third.add_argument('--third', type=lambda t: int(t, 16))
    third.add_argument('--port', type=lambda t: int(t, 16))
    a.add_argument('--bootstrap', action='store_true')
    a = a.parse_args()
    image = bytearray(sys.stdin.buffer.read() if a.input == '-' else open(a.input, 'rb').read())
    if image[2:8] != b'\x02\0BLDR':
        sys.exit('no BLDR header in the first sector')
    at = (image[9] + 1) * 16
    word = lambda n: struct.unpack_from('<I', image, at + n)[0]
    put = lambda n, v: struct.pack_into('<I', image, at + n, v)
    first, count = word(4), word(8)
    image[10] |= 0x80
    if a.third is not None:
        # The two other words of the three are the flash's read settings: the first is the free one.
        image[10] |= 2
        put(20, a.third ^ word(24) ^ word(28))
        part = a.third
    else:
        image[10] &= ~2
        part = a.port ^ NO_KEY
    key = first ^ word(16) ^ part or NO_KEY
    words = word(24) >> 8 & 8 != 0          # 0x100eb4: how the flash is read (a card always by its own DMA)
    ranges = [(first, count)]
    if a.bootstrap:
        # the call in the stock header's code: to, first sector, count, flags (0x1049e0)
        if struct.unpack_from('<4I', image, 0x78) != (0, 1, 16, 0):
            sys.exit('the header does not have the stock one\'s code')
        struct.pack_into('<I', image, 0x84, 10)
        ranges.append((1, 16))
    for start, n in ranges:
        image[start * 512:(start + n) * 512] = scramble(image[start * 512:(start + n) * 512], key, words)
    if not image[10] & 4:
        image[11] = 0
        image[11] = -sum(image[:512]) & 0xff
    print(f'key {key:08x} = {first:08x} ^ {word(16):08x} ^ {part:08x}', file=sys.stderr)
    (sys.stdout.buffer if a.output == '-' else open(a.output, 'wb')).write(image)


if __name__ == '__main__':
    main()
