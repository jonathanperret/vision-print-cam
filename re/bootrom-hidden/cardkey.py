# Does the flash key (bit 5 of 0x9000) change what is read from the CARD? No (camera, 2026-12-25). Reads the card's sector 0 only; nothing is sent to the flash or
# written to the card. The BootROM sets the key around its reads of the card too (0x101990), but the card has its own controller, 0x9880..0x989c.
#   python cardkey.py       (romprobe running, a card in; restart the camera afterwards: the card is left as no driver expects it)
# Each reading goes to memory not used before, so nothing of it is in the data cache. The key's state 0x9268 is read after each: a block that passes
# makes 128 steps (words) or 512 (bytes).
import struct
from hand import *
CONTROL, EVENT, CLOCK = 0x9880, 0x9884, 0x9888
C, K = 0xeff43caf, 0x12345678
def step(k): return (k ^ C) >> 1 | 0x80000000 if k & 1 else k >> 1
def sequence(k, words):
    out = b''
    for _ in range(128 if words else 512):
        if words: out += struct.pack('<I', k); k = step(k)
        else: k = step(k); out += bytes([k & 255])
    return out, k
class Card:
    # as rust-sdk/jt5295/src/sd.rs does it, slowly: 144 MHz / 256
    def __init__(s, p):
        s.p, s.to = p, 0x02300000
        s.up(0x8840, 1 << 22, 0); s.up(0x9280, 0, 1 << 12); s.up(0x8344, 0, 1 << 16); s.up(0x8100, 0, 7); s.up(0x8080, 0, 7); s.up(0x80c0, 7, 0)
        s.up(0x8000, 4, 0); s.up(0x8040, 4, 2)
        s.w(CONTROL, 0); s.w(CONTROL, 0x42); s.w(CLOCK, 255); s.w(EVENT, 0); s.w(0x9894, 0); s.up(CONTROL, 0, 1); time.sleep(0.02)
        s.command(0, 0, 2)
        new = s.command(8, 0x1aa, quiet=True) == 0x1aa
        if not new: s.command(0, 0, 2)
        for _ in range(500):
            s.command(55, 0)
            r = s.command(41, 0x40ff8000 if new else 0x00ff8000)
            if r >> 31: break
        else: raise RuntimeError('the card does not get ready')
        s.command(2, 0, 3); a = s.command(3, 0) & 0xffff0000
        s.command(7, a, 5); s.command(16, 512)
    def r(s, n): return spr(s.p, n)
    def w(s, n, v): spr_write(s.p, n, v & 0xffffffff)
    def up(s, n, mask, v): s.w(n, s.r(n) & ~mask | v)
    def wait(s, bit):
        for _ in range(2000):
            v = s.r(CONTROL)
            if v & bit: return v
        raise TimeoutError(f'9880 = {v:x}')
    def command(s, n, argument, mode=1, quiet=False):
        s.w(0x9898, n | 0x40); s.w(0x989c, argument); s.w(EVENT, 0x20000); s.w(0x988c, 0x2000); s.w(EVENT, mode)
        v = s.wait(0x20000); r = s.r(0x989c); s.w(EVENT, 0x20000)
        if v & 1 << 19 and n and not quiet: raise RuntimeError(f'no reply to command {n}')
        return r
    def sector0(s):
        s.to += 0x1000
        s.w(0x9890, s.to); s.w(EVENT, 0x8000); s.w(0x9894, 512); s.up(EVENT, 0, 0x10); s.up(CONTROL, 2, 0)
        s.command(17, 0); v = s.wait(0x8000); s.w(EVENT, 0x8000); s.w(0x9894, 0)
        if v & 0x10800: raise RuntimeError(f'the block did not come whole: 9880 = {v:x}')
        return s.p.c.read(s.to, 512)
def main(p):
    c = Card(p); old = [(n, c.r(n)) for n in (0x9264, 0x9268, 0x9000)]
    try:
        plain = c.sector0(); print('key off:', plain[:8].hex(' '), '..', plain[-2:].hex(' '))
        assert plain[-2:] == b'\x55\xaa' and c.sector0() == plain, 'the controls fail'
        # as it is; as the BootROM has it when it reads a card (0x9000 = 0 since the table at 0x10658c); as for a read of the flash
        for control in (old[2][1] & ~0x20, 0, 0x01115005):
            for key in (K, 0x9abcdef1):
                c.w(0x9000, control); c.w(0x9264, C); c.w(0x9268, key); c.w(0x9000, control | 0x20)
                d = c.sector0(); after = c.r(0x9268); c.w(0x9000, control)
                x = bytes(i ^ j for i, j in zip(d, plain))
                says = 'NOT changed' if not any(x) else 'as the flash by words' if x == sequence(key, 1)[0] else 'as the flash by bytes' if x == sequence(key, 0)[0] else 'changed in another way: ' + x[:16].hex(' ')
                print(f'9000 = {control | 0x20:08x}, key {key:08x}: {says}; 9268 after {after:08x} ' + ('(not moved)' if after == key else f'(words: {sequence(key, 1)[1]:08x}, bytes: {sequence(key, 0)[1]:08x})'), flush=True)
        assert c.sector0() == plain; print('key off again: as before')
    finally:
        for n, v in old: c.w(n, v)
if __name__ == '__main__':
    p = probe()
    try: main(p)
    finally: close(p)
