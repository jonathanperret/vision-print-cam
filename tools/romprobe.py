#!/usr/bin/env python3
"""The computer's side of rust-sdk/romprobe: asks the program on the camera to run code at an address, and reads back where it was stopped.

    from romprobe import Probe;  p = Probe();  r = p.run(0x100174, period=3, sled=2)

Needs romprobe.elf running on the camera (tools/ramlaunch.py) and the debug link (tools/apxd.py)."""
import re, struct, sys, time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
import apxd

RAM = 0x02000000
ARENA = (0x02100000, 0x00200000)            # where the registers of a run point: 31 windows of 64 KiB


def pattern(address):
    return 0x08000000 | ((address - RAM) >> 2) & 0xffffff


class Result:
    def __init__(self, words):
        (self.seq, self.vector, self.epc, self.sr, self.count, self.spr20, self.spr30, self.r480c) = words[:8]
        self.regs = list(words[8:40])
        self.changed = words[40]
        self.changes = [(words[41 + 2 * i], words[42 + 2 * i]) for i in range(min(self.changed, 8))]
        self.flag, self.carry = self.sr >> 9 & 1, self.sr >> 10 & 1

    def __repr__(self):
        return f'<{self.vector:x} at {self.epc:08x} F{self.flag} C{self.carry} {self.changes}>'


class Probe:
    def __init__(self, client=None, addresses=None):
        self.c = client or apxd.client()
        if addresses:
            self.req, self.res, self.back, self.selftest = addresses
            self.log = ''
            self.seq = struct.unpack('<I', self.c.read(self.res, 4))[0]
            return
        text = ''
        for _ in range(40):
            text += self.c.logs().decode('latin1')
            found = re.search(r'req ([0-9a-f]{8}) res ([0-9a-f]{8}) return ([0-9a-f]{8}) self ([0-9a-f]{8}) ready', text)
            if found:
                break
            time.sleep(0.1)
        else:
            raise SystemExit('romprobe is not running (no "ready" line in the log):\n' + text[-600:])
        self.log = text
        self.req, self.res, self.back, self.selftest = (int(x, 16) for x in found.groups())
        self.seq = struct.unpack('<I', self.c.read(self.res, 4))[0]

    def ask(self, op, target=0, period=0, sled=0, flags=0, scan=(0, 0), regs=None, wait=3.0):
        regs = list(regs or [0] * 32)
        self.seq = (self.seq + 1) & 0xffffffff or 1
        body = struct.pack('<7I32I', op, target, period, sled, flags, scan[0], scan[1], *regs)
        self.c.write(self.req + 4, body, raw=True)
        self.c.write(self.req, struct.pack('<I', self.seq), raw=True)
        end = time.monotonic() + wait
        while True:
            words = struct.unpack('<57I', self.c.read(self.res, 228))
            if words[0] == self.seq:
                return Result(words)
            if time.monotonic() > end:
                raise TimeoutError(f'no answer to request {self.seq} (target {target:08x})')

    def run(self, target, regs=None, period=1, sled=0, flags=0, scan=(0, 0)):
        regs = list(regs or [0] * 32)
        if regs[9] == 0:
            regs[9] = self.back
        return self.ask(1, target, period, sled, flags, scan, regs)

    def fill(self, base=ARENA[0], length=ARENA[1]):
        return self.ask(2, scan=(base, length), wait=10)

    def read(self, address, length):
        return self.c.read(address, length)


if __name__ == '__main__':
    p = Probe()
    print(p.log)
