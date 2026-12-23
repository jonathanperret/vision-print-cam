#!/usr/bin/env python3
"""Tests of the camera's CPU: builds the jobs, has the running cputests image (or the emulator) do them, and prints what they mean.

    ../../.venv/bin/python run.py speed            C1 to C4: timing of instructions, memory, caches; with the screen's DMA running
    ../../.venv/bin/python run.py values           C5: results and flags in odd cases, unaligned accesses (instructions the stock firmware uses)
    ../../.venv/bin/python run.py faults           C7: exceptions, one job at a time; stops at the first job the camera does not come back from
    ../../.venv/bin/python run.py optional         C6: instructions the stock firmware does not use, one at a time; only after `faults` went well
    options: --emulator  run in emu (jobs loaded with the image)      --only TEXT  jobs whose name contains TEXT      --out FILE.json

The image must have been started with tools/ramlaunch.py; this script never starts it. Needs no root and nobody at the camera.
"""
import argparse, json, os, struct, subprocess, sys, tempfile, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
CROSS = str(ROOT / 'appotech-sdk/toolchain/install/bin/or1k-appotech-elf-')
JOBS, RESULTS, RW = 0x02000000, 0x02040000, 64
DATA, DATA_B, CODE, SRAM = 0x020a0000, 0x02101000, 0x02170000, 0x3a00
GO, DONE = 0x21214f47, 0x454e4f44
TIMED, GUARDED = 1, 2
SCREEN, DROP_EACH = 1, 2
NONE, DROP, RING, JUMPS = range(4)
M = 0xffffffff
jobs = []                                                       # dicts: name, group, asm, fields, meta


def job(group, name, asm='', kind=TIMED, args=(), repeat=5, flags=0, code=CODE, sr=0, prescale=0, mode=0, skip=0, prep=(NONE, 0, 0, 0, 0), **meta):
    jobs.append(dict(group=group, name=name, asm=asm, kind=kind, args=(list(args) + [0] * 6)[:6], repeat=repeat, flags=flags, code=code, sr=sr,
                     prescale=prescale, mode=mode, skip=skip, prep=prep, meta=meta))


# ------------------------------------------------------------------ speed
def loop(body, count, setup='', tail=''):
    return f'{setup}\nl.sfeq r0,r0\n.p2alignl 5,0x15000000\n1:\n.rept {count}\n{body}\n.endr\nl.addi r3,r3,-1\nl.sfnei r3,0\nl.bf 1b\n{tail}\nl.jr r9\n'


def kernel(group, name, body, count=32, setup='', tail='', per=1, a=(), **k):
    """two lengths, so that everything outside the loop cancels out; per = instructions or events in one copy of the body"""
    for n in (100, 300):
        job(group, name, loop(body, count, setup, tail), args=[n, *a], n=n, count=count, per=per, **k)


def speed():
    c = 'C1'
    for prescale in (0, 1, 2, 3):
        job(c, f'clock check, timer divided by {1 << prescale}', loop('l.nop', 32), args=[3000], prescale=prescale)
    kernel(c, 'empty loop', '', 0)
    kernel(c, 'nop', 'l.nop'); kernel(c, 'nop, 16 times', 'l.nop', 16)
    kernel(c, 'nop, code in on-chip RAM', 'l.nop', 32, code=SRAM)
    kernel(c, 'empty loop, code in on-chip RAM', '', 0, code=SRAM)
    for name, body in (('movhi', 'l.movhi r7,1'), ('addi, each needs the one before', 'l.addi r5,r5,1'), ('add, independent', 'l.add r7,r5,r6'), ('or', 'l.or r7,r5,r6'),
                       ('sll', 'l.sll r7,r5,r6'), ('slli', 'l.slli r7,r5,7'), ('srai, chained', 'l.srai r5,r5,1'), ('sfeq', 'l.sfeq r5,r6'),
                       ('mul, independent', 'l.mul r7,r5,r6'), ('mul, chained', 'l.mul r5,r5,r6'), ('muli', 'l.muli r7,r5,77')):
        kernel(c, name, body, a=[0, 0x12345, 7])
    for name, x, y in (('0 / 7', 0, 7), ('100 / 7', 100, 7), ('7fffffff / 3', 0x7fffffff, 3), ('7fffffff / 7ffffffe', 0x7fffffff, 0x7ffffffe), ('-100 / 7', -100 & M, 7)):
        kernel(c, 'div ' + name, 'l.div r7,r5,r6', a=[0, x, y])
    kernel(c, 'divu ffffffff / 3', 'l.divu r7,r5,r6', a=[0, M, 3])
    for where, address in (('cached', DATA), ('on-chip', SRAM + 0x200)):
        here = 'l.sw 0(r4),r4\nl.sw 4(r4),r0'
        kernel(c, f'lwz, {where}', 'l.lwz r7,0(r4)', setup=here, a=[address])
        kernel(c, f'lwz chained (address from the load before), {where}', 'l.lwz r4,0(r4)', setup=here, a=[address])
        kernel(c, f'lwz + add using it, {where}', 'l.lwz r7,0(r4)\nl.add r6,r7,r7', setup=here, a=[address], per=1)
        kernel(c, f'lwz + nop + add using it, {where}', 'l.lwz r7,0(r4)\nl.nop\nl.add r6,r7,r7', setup=here, a=[address], per=1)
        kernel(c, f'lwz + add not using it, {where}', 'l.lwz r7,0(r4)\nl.add r6,r5,r5', setup=here, a=[address], per=1)
        kernel(c, f'lbz, {where}', 'l.lbz r7,1(r4)', setup=here, a=[address])
        kernel(c, f'lhs, {where}', 'l.lhs r7,2(r4)', setup=here, a=[address])
        kernel(c, f'sw, {where}', 'l.sw 4(r4),r5', setup=here, a=[address])
        kernel(c, f'sb, {where}', 'l.sb 5(r4),r5', setup=here, a=[address])
        kernel(c, f'sw + lwz of the same word, {where}', 'l.sw 4(r4),r5\nl.lwz r7,4(r4)', setup=here, a=[address], per=1)
        kernel(c, f'sw + nop, {where}', 'l.sw 4(r4),r5\nl.nop', setup=here, a=[address], per=1)
    kernel(c, 'lwz, unaligned by 1, cached', 'l.lwz r7,1(r4)', setup='l.sw 0(r4),r4\nl.sw 4(r4),r0', a=[DATA])
    kernel(c, 'j to the next instruction', 'l.j 2f\n2:'); kernel(c, 'j over one nop', 'l.j 2f\nl.nop\n2:')
    kernel(c, 'bf taken', 'l.bf 2f\nl.nop\n2:'); kernel(c, 'bnf not taken', 'l.bnf 2f\n2:')
    kernel(c, 'xori, sfnei, bf taken every other time over a nop', 'l.xori r7,r7,1\nl.sfnei r7,0\nl.bf 2f\nl.nop\n2:')
    kernel(c, 'jal + jr r9 (call and return)', 'l.jal 7b', setup='l.ori r17,r9,0\nl.j 1f\n.p2alignl 4,0x15000000\n7: l.jr r9', tail='l.ori r9,r17,0')
    kernel(c, 'mfspr 0x18', 'l.mfspr r7,r0,0x18'); kernel(c, 'mfspr 0x9834 (timer)', 'l.mfspr r7,r5,0', a=[0, 0x9834])
    kernel(c, 'mtspr 0x9828 (idle timer)', 'l.mtspr r5,r0,0', a=[0, 0x9828])

    def streams(c, flags=0):
        size = 0x20000
        for name, body, bytes_, count in (('read, words', 'l.lwz r7,0(r4)\nl.lwz r7,4(r4)\nl.lwz r7,8(r4)\nl.lwz r7,12(r4)\nl.addi r4,r4,16', 16, 4),
                                          ('write, words', 'l.sw 0(r4),r6\nl.sw 4(r4),r6\nl.sw 8(r4),r6\nl.sw 12(r4),r6\nl.addi r4,r4,16', 16, 4),
                                          ('copy, words', 'l.lwz r7,0(r4)\nl.lwz r8,4(r4)\nl.lwz r11,8(r4)\nl.lwz r13,12(r4)\nl.sw 0(r5),r7\nl.sw 4(r5),r8\nl.sw 8(r5),r11\nl.sw 12(r5),r13\n'
                                                          'l.addi r4,r4,16\nl.addi r5,r5,16', 16, 4),
                                          ('copy, bytes', 'l.lbz r7,0(r4)\nl.sb 0(r5),r7\nl.addi r4,r4,1\nl.addi r5,r5,1', 1, 4)):
            total = size if bytes_ == 16 else size // 4
            job(c, name + ', main RAM, 128K' if total == size else name + ', main RAM, 32K', loop(body, count), args=[total // (bytes_ * count), DATA, DATA_B, 0x5a5a5a5a], prescale=3, flags=flags, bytes=total)
        ring = loop('l.lwz r4,0(r4)', 32)
        job(c, 'chained loads, 128K in random order, main RAM', ring, args=[256, DATA], prescale=3, flags=flags, prep=(RING, DATA, 8192, 16, 1), loads=8192)
        job(c, 'chained loads, 1K, cached', ring, args=[256, DATA], prescale=3, flags=flags, prep=(RING, DATA, 64, 16, 1), loads=8192)
        job(c, 'jumps, 64K of code in random order', '', args=[2, 0], code=DATA, prescale=3, flags=flags, prep=(JUMPS, DATA, 4096, 16, 1), loads=8192)
        job(c, 'instructions only, in the instruction cache', loop('l.nop', 32), args=[256], prescale=3, flags=flags, loads=8192)
    streams('C2')
    for name, body in (('read, words', 'l.lwz r7,0(r4)\nl.lwz r7,4(r4)\nl.lwz r7,8(r4)\nl.lwz r7,12(r4)'), ('write, words', 'l.sw 0(r4),r6\nl.sw 4(r4),r6\nl.sw 8(r4),r6\nl.sw 12(r4),r6')):
        for where, address in (('on-chip RAM', SRAM), ('main RAM, cached', DATA)):
            job('C2', f'{name}, {where}', loop(body, 8), args=[1024, address, 0, 0], prescale=3, bytes=0x20000)
    job('C2', 'copy, words, main RAM to on-chip RAM, 32K in pieces of 512', 'l.ori r8,r5,0\n1:\nl.ori r5,r8,0\n.rept 32\nl.lwz r7,0(r4)\nl.lwz r11,4(r4)\nl.lwz r13,8(r4)\nl.lwz r15,12(r4)\n'
        'l.sw 0(r5),r7\nl.sw 4(r5),r11\nl.sw 8(r5),r13\nl.sw 12(r5),r15\nl.addi r4,r4,16\nl.addi r5,r5,16\n.endr\nl.addi r3,r3,-1\nl.sfnei r3,0\nl.bf 1b\nl.jr r9', args=[64, DATA, SRAM],
        prescale=3, flags=DROP_EACH, prep=(DROP, DATA, 0x8000, 0, 0), bytes=0x8000)

    c, chase = 'C3', loop('l.lwz r4,0(r4)', 32)
    for size in (0x400, 0x800, 0x1000, 0x1800, 0x2000, 0x3000, 0x4000, 0x6000, 0x8000, 0x10000, 0x20000):
        job(c, 'data size', chase, args=[1024, DATA], prescale=3, prep=(RING, DATA, size // 16, 16, 1), loads=32768, x=size)
        job(c, 'code size', '', args=[max(1, 32768 // (size // 16)), 0], code=DATA, prescale=3, prep=(JUMPS, DATA, size // 16, 16, 1), loads=max(1, 32768 // (size // 16)) * (size // 16), x=size)
    for stride in (4, 8, 16, 32, 64, 128):
        job(c, 'data line', chase, args=[1024, DATA], prescale=3, prep=(RING, DATA, 0x20000 // stride, stride, 0), loads=32768, x=stride)
        job(c, 'code line', '', args=[1, 0], code=DATA, prescale=3, prep=(JUMPS, DATA, 0x20000 // stride, stride, 0), loads=0x20000 // stride, x=stride)
    for stride in (0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000):
        for ways in (1, 2, 3, 4, 5, 6, 8, 9, 12, 16):
            job(c, 'data ways', chase, args=[256, DATA], prescale=3, prep=(RING, DATA, ways, stride, 1), loads=8192, x=[stride, ways])
            job(c, 'code ways', '', args=[8192 // ways, 0], code=DATA, prescale=3, prep=(JUMPS, DATA, ways, stride, 1), loads=8192 // ways * ways, x=[stride, ways])
    for name, body in (('load', 'l.lwz r7,0(r4)'), ('store', 'l.sw 0(r4),r6'), ('load, then load the next word', 'l.lwz r7,0(r4)\nl.lwz r7,4(r4)'), ('store, then load the next word', 'l.sw 0(r4),r6\nl.lwz r7,4(r4)'),
                       ('store all four words', 'l.sw 0(r4),r6\nl.sw 4(r4),r6\nl.sw 8(r4),r6\nl.sw 12(r4),r6'), ('load the last word first, then the first', 'l.lwz r7,12(r4)\nl.lwz r7,0(r4)')):
        job(c, 'cold line: ' + name, loop(body + '\nl.addi r4,r4,16', 8), args=[32, DATA], flags=DROP_EACH, prep=(DROP, DATA, 0x2000, 0, 0), loads=256)
        job(c, 'cold line with 40 instructions after: ' + name, loop(body + '\nl.addi r4,r4,16\n.rept 40\nl.nop\n.endr', 4), args=[64, DATA], flags=DROP_EACH, prep=(DROP, DATA, 0x2000, 0, 0), loads=256)
    walk = 'l.lwz r5,0(r4)\n{}\nl.ori r4,r5,0'
    job(c, 'walk through 128K, lines stay clean', loop(walk.format('l.nop'), 16), args=[512, DATA], prescale=3, prep=(RING, DATA, 8192, 16, 1), loads=8192)
    job(c, 'walk through 128K, every line dirtied', loop(walk.format('l.sw 4(r4),r0'), 16), args=[512, DATA], prescale=3, prep=(RING, DATA, 8192, 16, 1), loads=8192)
    streams('C4', SCREEN)
    # short mixtures, to check that the single costs add up; the first is the stock firmware's delay loop (12 cycles a pass, printer1 on the camera)
    LOOP = 'l.lwz r7,0(r4)\nl.addi r7,r7,-1\nl.sfnei r7,0x7fff\nl.sw 0(r4),r7\nl.bnf 2f\nl.nop\nl.j 2f\n2:'
    for where, address in (('cached', DATA), ('on-chip', SRAM + 0x200)):
        for name, body in (('stock delay loop', LOOP), ('lwz addi sfnei sw', 'l.lwz r7,0(r4)\nl.addi r7,r7,-1\nl.sfnei r7,0x7fff\nl.sw 0(r4),r7'),
                           ('sw bnf nop j', 'l.sfeq r0,r0\nl.sw 0(r4),r7\nl.bnf 2f\nl.nop\nl.j 2f\n2:'), ('sw nop j', 'l.sw 0(r4),r7\nl.nop\nl.j 2f\n2:'), ('sw j', 'l.sw 0(r4),r7\nl.j 2f\n2:'),
                           ('sw nop nop', 'l.sw 0(r4),r7\nl.nop\nl.nop'), ('sw nop nop nop nop', 'l.sw 0(r4),r7\nl.nop\nl.nop\nl.nop\nl.nop'), ('lwz nop nop', 'l.lwz r7,0(r4)\nl.nop\nl.nop'), ('lwz j', 'l.lwz r7,0(r4)\nl.j 2f\n2:'),
                           ('lwz nop sw', 'l.lwz r7,0(r4)\nl.nop\nl.sw 0(r4),r6'), ('sw nop lwz', 'l.sw 0(r4),r6\nl.nop\nl.lwz r7,0(r4)'), ('sw nop sw', 'l.sw 0(r4),r6\nl.nop\nl.sw 4(r4),r6'), ('lwz sw', 'l.lwz r7,0(r4)\nl.sw 4(r4),r6')):
            kernel('C9', f'{name}, {where}', body, 16, setup='l.sw 0(r4),r4\nl.sw 4(r4),r0', a=[address])


# ------------------------------------------------------------------ values: what the manual (or C) expects, beside what the chip does
def s(x): return x - (1 << 32) if x >> 31 else x
def quotient(a, b): return int(abs(s(a)) / 1) // abs(s(b)) * (1 if (s(a) < 0) == (s(b) < 0) else -1) & M
def ror(a, n): n &= 31; return (a >> n | a << (32 - n)) & M if n else a
CORNERS = [0, 1, 2, 7, 0x7fffffff, 0x80000000, 0x80000001, M, 0x12345678, 0xdeadbeef, 0x00008000, 0x0000ff80]


def op(group, name, asm, a, b=0, expect=None, sr=0, **k):
    job(group, name, asm + '\nl.jr r9', GUARDED, args=[a, b, 0x11111111, 0x22222222, 0x33333333, 0x44444444], sr=sr, expect=expect, a=a, b=b, **k)


UNALIGNED = 'l.movhi r7,0x0302\nl.ori r7,r7,0x0100\nl.sw 0(r4),r7\nl.movhi r7,0x0706\nl.ori r7,r7,0x0504\nl.sw 4(r4),r7\nl.movhi r7,0x0b0a\nl.ori r7,r7,0x0908\nl.sw 8(r4),r7\nl.movhi r7,0\n'


def values():
    c = 'C5'
    for a in CORNERS:
        for b in CORNERS:
            op(c, 'mul', 'l.mul r7,r3,r4', a, b, s(a) * s(b) & M)
            op(c, 'div', 'l.div r7,r3,r4', a, b, quotient(a, b) if b else None)
            op(c, 'divu', 'l.divu r7,r3,r4', a, b, a // b if b else None)
    for n in (0, 1, 31, 32, 33, 63, 64, 0x80000000, M):
        for name, f in (('sll', lambda a, n: a << n & M), ('srl', lambda a, n: a >> n), ('sra', lambda a, n: s(a) >> n & M)):
            op(c, name, f'l.{name} r7,r3,r4', 0x80c0ffe1, n, f(0x80c0ffe1, n & 31))
    for name, word in (('slli by 32 (bit 5 of the field set)', 0xb8e30020), ('srli by 33', 0xb8e30061), ('srai by 32', 0xb8e300a0)):
        op(c, name, f'.word {word:#x}', 0x80c0ffe1)
    for sr in (0, 0x400):
        for a, b in ((M, 1), (0x7fffffff, 1), (1, 2), (0x80000000, 0x80000000), (5, 3), (3, 5), (0x80000000, 1), (0, 0)):
            cin = sr >> 10
            for name, r, carry in (('add', a + b, a + b > M), ('sub', a - b, a < b), ('addc', a + b + cin, a + b + cin > M)):
                op(c, name, f'l.{name} r7,r3,r4', a, b, r & M, sr, carry=int(carry))
        for name, asm in (('and', 'l.and r7,r3,r4'), ('sll', 'l.sll r7,r3,r4'), ('mul', 'l.mul r7,r3,r4'), ('div', 'l.div r7,r3,r4'), ('lwz', 'l.lwz r7,0(r5)'), ('sfeq', 'l.sfeq r3,r4')):
            op('C5 carry kept', name, asm.replace('0(r5)', '0(r0)'), M, 3, None, sr)
    op(c, 'addi', 'l.addi r7,r3,-1', 1, 0, 0, 0, carry=1); op(c, 'addic', 'l.addic r7,r3,5', M, 0, 5, 0x400, carry=1)
    op(c, 'write to r0', 'l.addi r0,r3,1\nl.ori r7,r0,0\nl.movhi r0,0', 5, 0, 0)
    for where, base in (('cached', DATA + 0x100), ('on-chip', SRAM + 0x200)):
        memory = bytes(range(12))
        for k in range(8):
            for name, size, sign in (('lwz', 4, 0), ('lhz', 2, 0), ('lhs', 2, 1)):
                if name == 'lhs' and k > 3: continue
                op(c, f'{name}, {where}, offset {k}', UNALIGNED + f'l.{name} r7,{k}(r4)', 0, base, int.from_bytes(memory[k:k + size], 'little'), offset=k % size)
        op(c, f'lwz, {where}, crossing a 16-byte line', 'l.movhi r7,0x1312\nl.ori r7,r7,0x1110\nl.sw 0(r4),r7\nl.movhi r7,0x1716\nl.ori r7,r7,0x1514\nl.sw 4(r4),r7\nl.lwz r7,2(r4)', 0, base + 12, 0x15141312, offset=2)
        for k in range(4):
            for name, size in (('sw', 4), ('sh', 2), ('sb', 1)):
                after = bytearray(memory); after[k:k + size] = bytes((0xd1, 0xc1, 0xb1, 0xa1))[:size]
                op(c, f'{name}, {where}, offset {k}', UNALIGNED + f'l.movhi r5,0xa1b1\nl.ori r5,r5,0xc1d1\nl.{name} {k}(r4),r5\nl.lwz r7,0(r4)\nl.lwz r8,4(r4)', 0, base, int.from_bytes(after[:4], 'little'),
                   expect8=int.from_bytes(after[4:8], 'little'), offset=k % size)


def faults():
    c = 'C7'
    for mode, how in ((0, 'jump out'), (1, 'leave with l.rfe')):
        op(c, f'system call, {how}', 'l.ori r7,r0,1\nl.sys 5\nl.ori r7,r0,2', 0, mode=mode, vector=0xc0)
    op(c, 'system call, go on after it', 'l.ori r7,r0,1\nl.sys 5\nl.addi r7,r7,2', 0, mode=2, skip=0, vector=0xc0, sr=0x600)
    op(c, 'trap', 'l.trap 1', 0, mode=1, vector=0xe0)
    op(c, 'reserved opcode 0x3f', '.word 0xfc000000', 0, mode=1, vector=0x70)
    op(c, 'load from an address with nothing behind it (0x7ffffff0)', 'l.movhi r4,0x7fff\nl.ori r4,r4,0xfff0\nl.lwz r7,0(r4)', 0, mode=1, vector=0x20)
    op(c, 'jump to an unaligned address', 'l.ori r17,r9,0\nl.addi r11,r11,18\nl.jalr r11\nl.nop\nl.nop\nl.nop', 0, mode=1, vector=0x60)


def optional():
    c = 'C6'
    for a in CORNERS:
        low = (a & -a).bit_length()
        op(c, 'ff1', 'l.ff1 r7,r3', a, 0, low); op(c, 'fl1', 'l.fl1 r7,r3', a, 0, a.bit_length())
        op(c, 'exths', 'l.exths r7,r3', a, 0, ((a & 0xffff ^ 0x8000) - 0x8000) & M); op(c, 'extbs', 'l.extbs r7,r3', a, 0, ((a & 0xff ^ 0x80) - 0x80) & M)
        op(c, 'exthz', 'l.exthz r7,r3', a, 0, a & 0xffff); op(c, 'extbz', 'l.extbz r7,r3', a, 0, a & 0xff)
        op(c, 'extws', 'l.extws r7,r3', a, 0, a); op(c, 'extwz', 'l.extwz r7,r3', a, 0, a)
        op(c, 'rori', 'l.rori r7,r3,5', a, 0, ror(a, 5)); op(c, 'ror', 'l.ror r7,r3,r4', a, 9, ror(a, 9))
        op(c, 'cmov, flag set', 'l.cmov r7,r3,r4', a, 99, a, 0x200); op(c, 'cmov, flag clear', 'l.cmov r7,r3,r4', a, 99, 99)
        op(c, 'mulu', 'l.mulu r7,r3,r4', a, 0xdeadbeef, a * 0xdeadbeef & M)
        op(c, 'muli', 'l.muli r7,r3,-3', a, 0, s(a) * -3 & M)
    op(c, 'mac twice, then macrc', 'l.macrc r7\nl.mac r3,r4\nl.mac r3,r4\nl.macrc r7', 1000, 77, 154000)
    op(c, 'maci', 'l.macrc r7\nl.maci r3,9\nl.macrc r7', 1000, 0, 9000); op(c, 'msb', 'l.macrc r7\nl.msb r3,r4\nl.macrc r7', 10, 3, -30 & M)
    op(c, 'muld, then macrc', 'l.muld r3,r4\nl.macrc r7', 1000, 77, 77000)
    for name in ('msync', 'psync', 'csync'): op(c, name, f'l.ori r7,r3,0\nl.{name}', 5, 0, 5)
    op(c, 'lwa', 'l.ori r7,r0,77\nl.sw 0(r4),r7\nl.lwa r7,0(r4)', 0, DATA, 77); op(c, 'adrp', 'l.adrp r7,0', 0, 0)
    op(c, 'lwa + swa', 'l.sw 0(r4),r0\nl.lwa r8,0(r4)\nl.swa 0(r4),r5\nl.lwz r7,0(r4)', 0, DATA, 0x11111111)
    op(c, 'float add', 'lf.add.s r7,r3,r4', 0x3f800000, 0x40000000, 0x40400000)
    for k in range(1, 9): op('C8 (only by hand)', f'cust{k}', f'.word {0x70000000 + ((k - 1) << 26 if k < 5 else 0xc << 26 | (k - 5) << 26):#x}', 1, 2)


# ------------------------------------------------------------------ building and running
def assemble(selected):
    texts = sorted({j['asm'] for j in selected if j['asm']})
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        (d / 'a.s').write_text('.nodelay\n.text\n' + ''.join(f'.balign 32,0\nblob{i}:\n{t}\n.balign 4\nend{i}:\n' for i, t in enumerate(texts)))
        subprocess.run([CROSS + 'gcc', '-mappotech', '-c', '-o', d / 'a.o', d / 'a.s'], check=True)
        subprocess.run([CROSS + 'ld', '-EL', '-Ttext=0', '-e', '0', '-o', d / 'a.elf', d / 'a.o'], check=True)
        subprocess.run([CROSS + 'objcopy', '-O', 'binary', d / 'a.elf', d / 'a.bin'], check=True)
        at = {n: int(a, 16) for a, _, n in (l.split() for l in subprocess.run([CROSS + 'nm', d / 'a.elf'], check=True, capture_output=True, text=True).stdout.splitlines())}
        data = (d / 'a.bin').read_bytes()
    return {t: data[at[f'blob{i}']:at[f'end{i}']] for i, t in enumerate(texts)}


def pack(selected, blobs):
    out = b'JOBS' + struct.pack('<3I', GO, len(selected), 0)
    for j in selected:
        code = blobs[j['asm']] if j['asm'] else b''
        assert j['code'] != SRAM or len(code) <= 0x200, j['name']
        out += struct.pack('<20I', j['kind'], j['repeat'], j['flags'], len(code) // 4, j['code'], *j['args'], j['sr'], j['prescale'], j['mode'], j['skip'], *j['prep']) + code
    assert len(out) <= RESULTS - JOBS and len(selected) <= 1024, (len(out), len(selected))
    return out


def on_emulator(selected, blobs):
    with tempfile.TemporaryDirectory() as d:
        d = Path(d); (d / 'jobs').write_bytes(pack(selected, blobs))
        p = subprocess.run([ROOT / 'emu/target/release/vpcemu', HERE / 'build/CPUTESTS.APX', '--ram-at', f'1:{JOBS:x}:{d / "jobs"}', '--timer3', '--seconds', '13', '-v',
                            '--dump', f'{RESULTS:x}:{4 * RW * len(selected)}:{d / "out"}'], capture_output=True, text=True, env={**os.environ, 'VPCEMU_IRQ': 'on'})
        (HERE / 'emu-out').mkdir(exist_ok=True); (HERE / 'emu-out/last.log').write_text(p.stderr + p.stdout)
        if not (d / 'out').exists(): sys.exit(p.stderr[-3000:])
        return (d / 'out').read_bytes()


class Camera:
    def __init__(self):
        sys.path.insert(0, str(ROOT / 'tools'))
        import apxd
        self.c = apxd.client()
        build = self.c.info()['build_id']
        wanted = (HERE / 'build/CPUTESTS.APX').read_bytes()[56:80].rstrip(b'\0').decode()
        if build != wanted: sys.exit(f'the camera runs build {build}, not cputests {wanted}')

    def run(self, selected, blobs):
        data = pack(selected, blobs)
        words = data[:4] + bytes(4) + data[8:]
        self.c.write(JOBS, words); self.c.write(JOBS + 4, struct.pack('<I', GO), width=4)
        until = time.monotonic() + 60
        while struct.unpack('<I', self.c.read(JOBS + 4, 4, width=4))[0] != DONE:       # not answered while a list runs: hence the long timeout below
            if time.monotonic() > until: raise TimeoutError('the list did not finish in 60 s')
            time.sleep(0.02)
        return self.c.read(RESULTS, 4 * RW * len(selected))


def decode(selected, raw):
    for i, j in enumerate(selected):
        r = struct.unpack_from(f'<{RW}I', raw, 4 * RW * i)
        j['status'] = r[0]
        if j['kind'] == TIMED: j.update(least=r[1] << j['prescale'], most=r[2] << j['prescale'], total=r[3] << j['prescale'], ticks=r[4], busy=r[5])
        else: j.update(vector=r[1], count=r[2], sr_in=r[3], sr_out=r[4], s18=r[5], s20=r[6], s30=r[7], s40=r[8], regs=list(r[16:48]))


# ------------------------------------------------------------------ report
def report(done):
    lines = []
    say = lambda t='': (lines.append(t), print(t))
    for j in done:
        if j['status'] != 1: say(f'PROBLEM {j["group"]} {j["name"]}: status {j["status"]:x}')
    timed = [j for j in done if j['kind'] == TIMED and j['status'] == 1]
    groups = {}
    for j in timed: groups.setdefault((j['group'], j['name']), []).append(j)
    slope = lambda pair: (pair[1]['least'] - pair[0]['least']) / 200
    empty = {code: slope(p) for (g, n), p in groups.items() if n.startswith('empty loop') for code in [p[0]['code']]}
    for (g, n), p in groups.items():
        j = p[0]; m = j['meta']
        if 'count' in m and len(p) == 2:
            over = empty.get(j['code'], 0)
            v = slope(p) if not m['count'] else (slope(p) - over) / m['count']
            say(f'{g}  {v:8.3f} cycles  {n}' + ('  (whole loop: addi, sfnei, bf taken)' if not m['count'] else '') + ('' if max(q['most'] - q['least'] for q in p) < 40 else f'  [spread {max(q["most"] - q["least"] for q in p)}]'))
        elif n.startswith('clock'): say(f'{g}  {n}: {j["least"]} cycles, {j["total"] / j["ticks"] * 32768 / 1e6 if j["ticks"] else 0:.2f} MHz against the 32768 Hz clock')
        elif 'bytes' in m:
            say(f'{g}  {j["least"] / (m["bytes"] / 4):8.2f} cycles per word  {m["bytes"] / (j["least"] / 144e6) / 1e6:7.1f} MB/s  {n}' + (f'  most {j["most"] / j["least"]:.2f}x; screen busy {j["busy"]}/10' if j['flags'] & SCREEN else ''))
        elif 'x' not in m: say(f'{g}  {j["least"] / m["loads"]:8.2f} cycles each  {n}' + (f'  most {j["most"] / j["least"]:.2f}x; screen busy {j["busy"]}/10' if j['flags'] & SCREEN else ''))
        elif isinstance(m['x'], int): say(f'{g}  {n} (cycles each): ' + '  '.join(f'{q["meta"]["x"] if q["meta"]["x"] < 1024 else str(q["meta"]["x"] / 1024).replace(".0", "") + "K"}:{q["least"] / q["meta"]["loads"]:.1f}' for q in p))
        else:
            for stride in sorted({q['meta']['x'][0] for q in p}):
                say(f'{g}  {n}, addresses {stride} apart (number:cycles each): ' + '  '.join(f'{q["meta"]["x"][1]}:{q["least"] / q["meta"]["loads"]:.1f}' for q in p if q['meta']['x'][0] == stride))
    seen = {}
    for j in done:
        if j['kind'] != GUARDED or j['status'] != 1: continue
        m, r7 = j['meta'], j['regs'][7]
        cy, ov = j['sr_out'] >> 10 & 1, j['sr_out'] >> 11 & 1
        other = (j['sr_in'] ^ j['sr_out']) & ~0x600
        note = []
        if j['vector']: note.append(f'vector {j["vector"]:02x}, taken {j["count"]}, SPR 18 {j["s18"]:08x} 20 {j["s20"]:08x} 30 {j["s30"]:08x} 40 {j["s40"]:08x} (code at {j["code"]:08x}), r7 {r7:08x}, flags after {j["sr_out"]:08x}')
        elif j['group'] == 'C7': note.append(f'NO EXCEPTION, r7 {r7:08x}')
        elif m['expect'] is None: note.append(f'r7 {r7:08x}' + (f', carry {j["sr_in"] >> 10 & 1} -> {cy}, compare flag {j["sr_out"] >> 9 & 1}' if 'carry' in j['group'] else ''))
        elif r7 != m['expect']: note.append(f'r7 {r7:08x}, expected {m["expect"]:08x}')
        if 'expect8' in m and not j['vector'] and j['regs'][8] != m['expect8']: note.append(f'r8 {j["regs"][8]:08x}, expected {m["expect8"]:08x}')
        if 'carry' in m and cy != m['carry']: note.append(f'carry {cy}, expected {m["carry"]}')
        if other and not j['vector']: note.append(f'other status bits changed: {other:08x}')
        k = (j['group'], j['name']); t = seen.setdefault(k, [0, 0, []]); t[0] += 1
        if note: t[2].append(f'{m["a"]:08x},{m["b"]:08x}: ' + '; '.join(note))
        else: t[1] += 1
    for (g, n), (total, good, notes) in seen.items():
        say(f'{g}  {n}: {good} of {total} as expected' + ('' if not notes else ''))
        for t in notes[:14]: say('        ' + t)
        if len(notes) > 14: say(f'        ... {len(notes) - 14} more')
    return lines


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('sets', nargs='+', choices=['speed', 'values', 'faults', 'optional']); p.add_argument('--emulator', action='store_true')
    p.add_argument('--only'); p.add_argument('--out'); p.add_argument('--single', action='store_true', help='one job per list'); p.add_argument('--cust', action='store_true', help='include C8')
    o = p.parse_args()
    for name in o.sets: globals()[name]()
    selected = [j for j in jobs if (not o.only or o.only in j['name'] or o.only == j['group']) and (o.cust or not j['group'].startswith('C8'))]
    blobs, done = assemble(selected), []
    camera = None if o.emulator else Camera()
    # what may stop the camera goes one job per list, and nothing after a job that did not come back
    size = 1 if not o.emulator and (o.single or {'faults', 'optional'} & set(o.sets)) else 400
    for i in range(0, len(selected), size):
        part = selected[i:i + size]
        if size == 1: print('->', part[0]['group'], part[0]['name'], f'{part[0]["args"][0]:08x}', flush=True)
        try: raw = on_emulator(part, blobs) if o.emulator else camera.run(part, blobs)
        except Exception as e:
            print(f'STOPPED at {part[0]["group"]} {part[0]["name"]}: {e!r}'); break
        decode(part, raw); done += part
    lines = report(done)
    if o.out: Path(o.out).write_text(json.dumps(dict(report=lines, jobs=[{k: v for k, v in j.items() if k != 'asm'} for j in done]), indent=0))


if __name__ == '__main__':
    main()
