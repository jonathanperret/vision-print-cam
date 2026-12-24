#!/usr/bin/env python3
"""What run_emu_checks.sh's runs read from the flash and the card, and left on the card, checked from outside with a FAT32 reader of its
own (no FatFs here). Host only."""
import re
import struct
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
OUT = HERE / 'emu-out'
FLASH = HERE.parent.parent / 'dumps' / 'stock-flash.bin'
failed = []


def check(what, ok):
    print('  %-86s %s' % (what, 'ok' if ok else 'FAILED'))
    if not ok:
        failed.append(what)


class Fat32:
    def __init__(self, path):
        self.d = Path(path).read_bytes()
        self.base = struct.unpack_from('<I', self.d, 446 + 8)[0] * 512
        b = self.d[self.base:self.base + 512]
        self.spc, reserved, self.nfat = b[13], struct.unpack_from('<H', b, 14)[0], b[16]
        self.fatsz, self.root = struct.unpack_from('<I', b, 36)[0], struct.unpack_from('<I', b, 44)[0]
        self.fat = self.base + reserved * 512
        self.data = self.fat + self.nfat * self.fatsz * 512
        self.used = {}

    def next(self, c):
        return struct.unpack_from('<I', self.d, self.fat + 4 * c)[0] & 0x0fffffff

    def chain(self, c, owner):
        out = bytearray()
        while 2 <= c < 0x0ffffff8:
            if c in self.used:
                raise ValueError('cluster %d of %s also belongs to %s' % (c, owner, self.used[c]))
            self.used[c] = owner
            at = self.data + (c - 2) * self.spc * 512
            out += self.d[at:at + self.spc * 512]
            c = self.next(c)
        return bytes(out)

    def files(self, cluster=None, prefix='/'):
        raw, found = self.chain(cluster or self.root, prefix), {}
        for i in range(0, len(raw), 32):
            e = raw[i:i + 32]
            if e[0] == 0:
                break
            if e[0] == 0xe5 or e[11] == 15 or e[0] == ord('.'):
                continue
            name = e[:8].decode().strip() + ('.' + e[8:11].decode().strip() if e[8:11].strip() else '')
            first, size = struct.unpack_from('<H', e, 20)[0] << 16 | struct.unpack_from('<H', e, 26)[0], struct.unpack_from('<I', e, 28)[0]
            if e[11] & 16:
                found.update(self.files(first, prefix + name + '/'))
            else:
                found[prefix + name] = self.chain(first, prefix + name)[:size] if size else b''
        return found

    def lost(self):
        """clusters marked used that no file owns, and whether the FAT copies agree"""
        n = self.fatsz * 128
        marked = {c for c in range(2, n) if self.next(c)}
        same = self.nfat < 2 or self.d[self.fat:self.fat + self.fatsz * 512] == self.d[self.fat + self.fatsz * 512:self.fat + 2 * self.fatsz * 512]
        return len(marked - set(self.used)), same


def scene():
    raw = (OUT / 'busy.pgm').read_bytes()
    return raw[-640 * 480:]


def bmp_check(name, data, mirrored):
    ok = len(data) == 921654 and data[:2] == b'BM' and struct.unpack_from('<I', data, 2)[0] == 921654 and \
        struct.unpack_from('<IIiiHH', data, 10) == (54, 40, 640, 480, 1, 24)
    check('%s: a 640 x 480 24-bit BMP of %d bytes' % (name, len(data)), ok)
    if not ok:
        return
    grey = scene()
    worst = 0
    for y in range(480):
        row = data[54 + (479 - y) * 1920:][:1920]
        want = grey[y * 640:(y + 1) * 640][::-1 if mirrored else 1]
        worst = max(worst, max(abs(row[3 * x + 1] - want[x]) for x in range(640)))
    check('%s: every pixel is the scene the capture model sent%s (green off by at most %d)' % (name, ', mirrored' if mirrored else '', worst), worst <= 1)


def main():
    dump = FLASH.read_bytes()
    for log in [OUT / f'{session}.log' for session in ('camera', 'hot', 'paperout')]:
        m = re.search(r'devices: flash (\w+) "(.*?)" crc (\w+)', log.read_text(errors='replace'))
        if not m or m.group(1) != '5e4015' or int(m.group(3), 16) != zlib.crc32(dump):
            check('%s: the flash as read is the dump' % log.name, False)
    check('flash: all 2 MiB read in every run have the CRC of dumps/stock-flash.bin (%08x)' % zlib.crc32(dump), not failed)
    hello = (OUT / 'hello.txt').read_bytes()
    check('/HELLO.TXT read whole (%d bytes, crc %08x)' % (len(hello), zlib.crc32(hello)),
          '/HELLO.TXT %d bytes, crc %08x' % (len(hello), zlib.crc32(hello)) in (OUT / 'camera.log').read_text(errors='replace'))
    for before, after, new in (('card.img', 'card-after.img', ['/PHOTOS/IMG0042.BMP', '/PHOTOS/IMG0043.BMP']),):
        old, card = Fat32(OUT / before).files(), Fat32(OUT / after)
        files = card.files()
        check('%s: the new files are %s' % (after, ' '.join(new)), sorted(set(files) - set(old)) == new)
        check('%s: the files that were there are unchanged' % after, all(files.get(k) == v for k, v in old.items()))
        lost, same = card.lost()
        check('%s: no lost cluster (%d; the media marks are not counted), both FAT copies alike' % (after, lost), lost == 0 and same)
        for name in new:
            bmp_check(name, files.get(name, b''), name == new[1])      # the second one: with the selfie lens
    blank = OUT / 'card-blank-after.img'
    check('an unformatted card is left as it was', not blank.exists() or not any(blank.read_bytes()))


if __name__ == '__main__':
    main()
    sys.exit(1 if failed else 0)
