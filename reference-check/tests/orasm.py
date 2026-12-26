# Tiny OpenRISC (ORBIS32) encoder for the reference check. Encodings from the standard
# OpenRISC 1000 opcode map; the camera's CPU is little endian with no delay slots.
import struct, sys

def R(n): return n & 31

def movhi(d, k):   return (0x06 << 26) | (R(d) << 21) | (k & 0xffff)
def ori(d, a, k):  return (0x2a << 26) | (R(d) << 21) | (R(a) << 16) | (k & 0xffff)
def andi(d, a, k): return (0x29 << 26) | (R(d) << 21) | (R(a) << 16) | (k & 0xffff)
def addi(d, a, k): return (0x27 << 26) | (R(d) << 21) | (R(a) << 16) | (k & 0xffff)
def add(d, a, b):  return (0x38 << 26) | (R(d) << 21) | (R(a) << 16) | (R(b) << 11) | 0x0
def and_(d, a, b): return (0x38 << 26) | (R(d) << 21) | (R(a) << 16) | (R(b) << 11) | 0x3
def or_(d, a, b):  return (0x38 << 26) | (R(d) << 21) | (R(a) << 16) | (R(b) << 11) | 0x4
def sfeqi(a, k):   return (0x2f << 26) | (0x0 << 21) | (R(a) << 16) | (k & 0xffff)
def sfnei(a, k):   return (0x2f << 26) | (0x1 << 21) | (R(a) << 16) | (k & 0xffff)
def sw(off, a, b): return (0x35 << 26) | (((off >> 11) & 31) << 21) | (R(a) << 16) | (R(b) << 11) | (off & 0x7ff)
def lbz(d, off, a):return (0x23 << 26) | (R(d) << 21) | (R(a) << 16) | (off & 0xffff)
def sb(off, a, b):  return (0x36 << 26) | (((off >> 11) & 31) << 21) | (R(a) << 16) | (R(b) << 11) | (off & 0x7ff)
def mfspr(d, a, k):return (0x2d << 26) | (R(d) << 21) | (R(a) << 16) | (k & 0xffff)
def mtspr(a, b, k):return (0x30 << 26) | (((k >> 11) & 31) << 21) | (R(a) << 16) | (R(b) << 11) | (k & 0x7ff)
def j(n):          return (0x00 << 26) | (n & 0x3ffffff)
def bf(n):         return (0x04 << 26) | (n & 0x3ffffff)
def bnf(n):        return (0x03 << 26) | (n & 0x3ffffff)
def nop(k=0):      return 0x15000000 | (k & 0xffff)   # l.nop: top opcode 0x05, bits 25:24 = 1 (the reference's word)

def li32(d, v):
    """Load a 32-bit constant: movhi + ori (the reference's own advice, since l.ori takes 16 bits)."""
    return [movhi(d, (v >> 16) & 0xffff), ori(d, d, v & 0xffff)]

def assemble(items):
    """items: list of ints (words) or ('label', name) or ('bf'|'bnf'|'j', name) for branches to labels."""
    labels, pc, out = {}, 0, []
    for it in items:
        if isinstance(it, tuple) and it[0] == 'label':
            labels[it[1]] = pc
        else:
            pc += 4
    pc = 0
    for it in items:
        if isinstance(it, tuple) and it[0] == 'label':
            continue
        if isinstance(it, tuple):
            kind, name = it
            n = (labels[name] - pc) // 4
            w = {'bf': bf, 'bnf': bnf, 'j': j}[kind](n)
        else:
            w = it
        out.append(w)
        pc += 4
    return b''.join(struct.pack('<I', w) for w in out)   # little endian, as the camera reads it

def write_bin(path, data):
    open(path, 'wb').write(data)
