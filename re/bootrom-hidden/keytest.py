# What the flash key registers do to what is read: 0x9268 (key), 0x9264 (constant), bit 5 of 0x9000 (switch). Only reads the flash.
# The flash controller is driven from the computer, register by register, as rust-sdk/jt5295/src/flash.rs does. The switch is on only while data
# comes in, never while a command is sent: a command changed by the key could be an erase.
#   python keytest.py OUT.json       (romprobe running)
import json, sys
from hand import *
CONTROL, DMA, START, DONE, DATA, KEY, CONST = 0x9000, 0x900c, 0x9244, 0x9248, 0x9250, 0x9268, 0x9264
SHARED = ((0x8850, 0xf0000000, 0x30000000), (0x8844, 8, 0), (0x8840, 1 << 20, 0), (0x8344, 3 << 20, 1 << 20), (0x8100, 0xd00, 0xd00), (0x8040, 0xd00, 0), (0x8000, 0x400, 0x400))
buffer = [0x02300000]
class Flash:
    def __init__(s, p): s.p = p
    def r(s, n): return spr(s.p, n)
    def w(s, n, v): spr_write(s.p, n, v & 0xffffffff)
    def up(s, n, mask, v): s.w(n, s.r(n) & ~mask | v)
    def __enter__(s):
        s.saved = [(n, m, s.r(n) & m) for n, m, _ in SHARED]
        for n, m, v in SHARED: s.up(n, m, v)
        for n, v in ((CONTROL, 0x01115005), (0x9004, 0), (0x9008, 0), (DMA, 0), (START, 0x03ff0000), (DONE, 0), (0x924c, 5), (DATA, 0), (0x9254, 0), (0x9258, 0), (0x925c, 0),
                     (0x9260, 0xffff), (CONST, -1), (KEY, 0), (0x9270, 0x0fffffff), (0x926c, 0x0fffffff), (0x9274, 0), (0x9278, 0), (0x927c, 0)): s.w(n, v)
        return s
    def __exit__(s, *a):
        s.up(CONTROL, 0x22, 0); s.up(CONTROL, 0, 0x4000); s.up(CONTROL, 1, 0)
        for n, m, v in s.saved: s.up(n, m, v)
    def wait(s, flag):
        for _ in range(2000):
            if s.r(DONE) & flag: return
        raise TimeoutError('the flash controller does not finish')
    def send(s, b):
        assert not s.r(CONTROL) & 0x20, 'never a command with the key on'
        s.up(CONTROL, 0x80, 0); s.w(DATA, b); s.w(START, 1); s.wait(1)
    def receive(s):
        s.up(CONTROL, 0, 0x80); s.w(DATA, 0xff); s.w(START, 1); s.wait(1); return s.r(DATA) & 0xff
    def block(s, n):
        to = buffer[0]; buffer[0] += 0x1000         # memory nobody has read, so nothing of it is in the data cache
        s.up(CONTROL, 0, 2); s.up(DMA, 0, 0x85); s.w(0x9254, n // 4 - 1); s.w(0x9258, to); s.w(0x925c, 0x06000000); s.w(START, 0x20000); s.w(START, 2); s.wait(2)
        s.up(CONTROL, 2, 0); s.up(DMA, 0xc00ff, 0); return s.p.c.read(to, n)
    def read(s, address, n, key=None, const=0xeff43caf, dma=False):
        """The bytes, and register 0x9268 after each (or after the block)."""
        s.up(CONTROL, 0x20, 0); s.up(CONTROL, 0x4000, 0)
        try:
            for b in (3, address >> 16 & 255, address >> 8 & 255, address & 255): s.send(b)
            if key is not None: s.w(KEY, key); s.w(CONST, const); s.up(CONTROL, 0, 0x20)
            if dma: d = s.block(n); return d, [s.r(KEY)]
            d, k = [], []
            for _ in range(n): d.append(s.receive()); k.append(s.r(KEY))
            return bytes(d), k
        finally: s.up(CONTROL, 0x20, 0); s.up(CONTROL, 0, 0x4000)
if __name__ == '__main__':
    p = probe(); out = []
    with Flash(p) as f:
        f.up(CONTROL, 0x4000, 0); f.send(0x9f); print('chip', bytes(f.receive() for _ in range(3)).hex()); f.up(CONTROL, 0, 0x4000)
        a, _ = f.read(0, 32); b, _ = f.read(0, 512, dma=True)
        print('key off, bytes:', a[:16].hex(' ')); print('key off, block:', b[:16].hex(' '), flush=True)
        assert a[4:8] == b'BLDR' and b[:32] == a, 'the controls fail'
        plain = {}
        def case(address, n, key, const, dma):
            if (address, n) not in plain: plain[address, n] = f.read(address, n, dma=True)[0] if n % 32 == 0 else f.read(address, n)[0]
            d, k = f.read(address, n, key, const, dma); x = bytes(i ^ j for i, j in zip(d, plain[address, n]))
            out.append(dict(address=address, key=key, const=const, dma=dma, plain=plain[address, n].hex(), read=d.hex(), change=x.hex(), after=k))
            print(f'{address:06x} key {key:08x} const {const:08x} {"block" if dma else "bytes"}: change {x[:12].hex(" ")}  9268 after: {" ".join(f"{v:08x}" for v in k[:4])}', flush=True)
        C = 0xeff43caf
        for dma, n in ((False, 32), (True, 512)):
            for key, const in ((0, C), (1, C), (0x80000000, C), (0x12345678, C), (0x12345678, 0), (0x12345678, 0xffffffff), (0x12345678, 1)): case(0, n, key, const, dma)
            case(0x100000, n, 0x12345678, C, dma)
        assert f.read(0, 512, dma=True)[0] == b; print('key off again: as before')
    json.dump(out, open(sys.argv[1], 'w')); close(p)
