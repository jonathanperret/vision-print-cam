"""Makes memory card images of every kind the launcher's checks need: FAT12, FAT16 or FAT32, large clusters, files in pieces, damage.
emu/tools/mkfat32.py makes the usual one, and the folder entries used here."""
import random
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'emu/tools'))
from mkfat32 import entries_for, entry, long_entries  # noqa: E402,F401


class Card:
    """A volume being made. `scatter`: each file's clusters are all over the card."""

    def __init__(self, bits=32, spc=1, clusters=None, mbr=True, scatter=False, tail=0):
        self.bits, self.spc, self.scatter = bits, spc, scatter
        self.clusters = clusters or {12: 4000, 16: 5000, 32: 66000}[bits]
        self.start = 63 if mbr else 0
        self.fat = [0x0ffffff8, 0x0fffffff] + [0] * self.clusters
        self.data = {}
        self.free = list(range(2, self.clusters + 2))
        self.reserved, self.root_sectors = (32, 0) if bits == 32 else (1, 32)
        self.per_fat = -(-(self.clusters + 2) * bits // 8 // 512)
        self.root = self.put(b'') if bits == 32 else 0
        self.taken = {}
        self.folders = {self.root: b''}
        self.tail = tail

    def put(self, data, size=None):
        """Gives `data` clusters and returns the first."""
        step = 512 * self.spc
        count = max(1, -(-len(data) // step))
        if self.scatter:
            chain = random.sample(self.free, count)
            taken = set(chain)
            self.free = [c for c in self.free if c not in taken]
        else:
            chain, self.free = self.free[:count], self.free[count:]
        for n, c in enumerate(chain):
            self.fat[c] = chain[n + 1] if n + 1 < count else 0x0fffffff
            self.data[c] = data[n * step:(n + 1) * step]
        return chain[0]

    def chain(self, c):
        while c < 0x0ffffff8:
            yield c
            c = self.fat[c]

    def add(self, folder, name, data=None, flags=False):
        """A file, or a folder if there is no `data`. `flags`: a short name in small letters is noted in the short entry alone, as Windows does.
        Returns its first cluster."""
        long, short = entries_for(name.upper() if flags else name, self.taken.setdefault(folder, set()))
        assert not (flags and long)
        first = 0 if data == b'' else self.put(data if data is not None else b'')
        if data is None:
            self.folders[first] = entry(b'.          ', 16, first, 0) + entry(b'..         ', 16, 0, 0)
        e = entry(short, 0x10 if data is None else 0x20, first, len(data or b''))
        self.folders[folder] += long + (e[:12] + b'\x18' + e[13:] if flags else e)
        return first

    def save(self, path, damage=None):
        root = b''
        for first, entries in self.folders.items():
            if first == 0:
                root = entries
                continue
            step, chain = 512 * self.spc, list(self.chain(first))
            while len(chain) * step < len(entries) + 32:
                c = self.put(b'')
                self.fat[chain[-1]] = c
                chain.append(c)
            for n, c in enumerate(chain):
                self.data[c] = entries[n * step:(n + 1) * step]
        if damage:
            damage(self)
        data_at = self.start + self.reserved + 2 * self.per_fat + self.root_sectors
        total = data_at - self.start + self.clusters * self.spc
        image = bytearray((self.start + total + self.tail) * 512)
        boot = bytearray(512)
        boot[0:11] = b'\xeb\x58\x90MSWIN4.1'
        small = total < 65536 and self.bits != 32
        struct.pack_into('<HBHBHHBHHHII', boot, 11, 512, self.spc, self.reserved, 2, self.root_sectors * 16, total if small else 0, 0xf8,
                         0 if self.bits == 32 else self.per_fat, 63, 255, self.start, 0 if small else total)
        if self.bits == 32:
            struct.pack_into('<IHHI', boot, 36, self.per_fat, 0, 0, self.root)
        boot[510:512] = b'\x55\xaa'
        if self.start:
            struct.pack_into('<B3sB3sII', image, 446, 0, b'\0\2\0', {12: 1, 16: 6, 32: 12}[self.bits], b'\xfe\xff\xff', self.start, total)
            image[510:512] = b'\x55\xaa'
        image[self.start * 512:self.start * 512 + 512] = boot
        if self.bits == 12:
            table = bytearray(self.per_fat * 512 + 2)
            for n, v in enumerate(self.fat):
                w, = struct.unpack_from('<H', table, n * 3 // 2)
                struct.pack_into('<H', table, n * 3 // 2, w | (v & 0xfff) << (4 if n & 1 else 0))
        else:
            table = b''.join(struct.pack('<I' if self.bits == 32 else '<H', v & (0xffffffff >> (32 - self.bits))) for v in self.fat)
        for k in range(2):
            at = (self.start + self.reserved + k * self.per_fat) * 512
            image[at:at + self.per_fat * 512] = table[:self.per_fat * 512].ljust(self.per_fat * 512, b'\0')
        at = (data_at - self.root_sectors) * 512
        image[at:at + len(root)] = root
        for c, d in self.data.items():
            at = (data_at + (c - 2) * self.spc) * 512
            image[at:at + len(d)] = d
        path.write_bytes(image)
        return path
