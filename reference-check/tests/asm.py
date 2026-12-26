# Minimal OpenRISC (little endian, no delay slots) encoder for the reference-check programs.
# Encodings are the standard OpenRISC 1.0 ones; the reference says the CPU has no delay slots.
import struct, sys
M = 0xffffffff
class Asm:
    def __init__(s, base): s.base = base; s.items = []; s.labels = {}
    def pc(s): return s.base + 4 * len(s.items)
    def label(s, n): s.labels[n] = s.pc()
    def w(s, v): s.items.append(('w', v & M))
    def ref(s, kind, n, rd=0): s.items.append(('ref', kind, n, rd))
    def movhi(s, d, k): s.w((0x06 << 26) | (d << 21) | (k & 0xffff))
    def ori(s, d, a, k): s.w((0x2a << 26) | (d << 21) | (a << 16) | (k & 0xffff))
    def addi(s, d, a, k): s.w((0x27 << 26) | (d << 21) | (a << 16) | (k & 0xffff))
    def andr(s, d, a, b): s.w((0x38 << 26) | (d << 21) | (a << 16) | (b << 11) | 0x3)
    def add(s, d, a, b): s.w((0x38 << 26) | (d << 21) | (a << 16) | (b << 11) | 0x0)
    def li(s, d, v): s.movhi(d, (v >> 16) & 0xffff); s.ori(d, d, v & 0xffff)
    def lwz(s, d, a, i): s.w((0x21 << 26) | (d << 21) | (a << 16) | (i & 0xffff))
    def sw(s, i, a, b): i &= 0xffff; s.w((0x35 << 26) | (((i >> 11) & 0x1f) << 21) | (a << 16) | (b << 11) | (i & 0x7ff))
    def sb(s, i, a, b): i &= 0xffff; s.w((0x36 << 26) | (((i >> 11) & 0x1f) << 21) | (a << 16) | (b << 11) | (i & 0x7ff))
    def sf(s, cond, a, b): s.w((0x39 << 26) | (cond << 21) | (a << 16) | (b << 11))  # 0 eq 1 ne 4 ltu 3 geu
    def bf(s, n): s.ref('bf', n)
    def bnf(s, n): s.ref('bnf', n)
    def j(s, n): s.ref('j', n)
    def nop(s): s.w(0x15000000)
    def mtspr(s, spr, b): s.w((0x30 << 26) | (((spr >> 11) & 0x1f) << 21) | (0 << 16) | (b << 11) | (spr & 0x7ff))
    def mfspr(s, d, spr): s.w((0x2d << 26) | (d << 21) | (0 << 16) | (spr & 0xffff))
    def set_spr(s, spr, v, tmp=27): s.li(tmp, v); s.mtspr(spr, tmp)
    def bytes(s):
        out = bytearray()
        for it in s.items:
            if it[0] == 'w': out += struct.pack('<I', it[1]); continue
            _, kind, n, _ = it
            here = s.base + 4 * len(out) // 4  # placeholder, recomputed below
        # second pass with real addresses
        out = bytearray(); pc = s.base
        for it in s.items:
            if it[0] == 'w': v = it[1]
            else:
                _, kind, n, _ = it
                off = (s.labels[n] - pc) // 4
                op = {'bf': 0x04, 'bnf': 0x03, 'j': 0x00}[kind]
                v = ((op << 26) | (off & 0x3ffffff)) & M
            out += struct.pack('<I', v); pc += 4
        return bytes(out)
