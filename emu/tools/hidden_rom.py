#!/usr/bin/env python3
"""The BootROM's hidden first KiB as instructions, for the emulator: core/src/hidden.rs, made from re/bootrom-hidden/listing.txt.

    hidden_rom.py            writes it
    hidden_rom.py --check    says whether it is current (cargo test -p vpc-core runs this)

The words are encoded from what each was seen to do on the camera; they are not a dump. A word whose effect is not known has no encoding:
the emulator stops there."""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / 're/bootrom-hidden'
OUT = ROOT / 'emu/core/src/hidden.rs'
BASE, SIZE = 0x100000, 0x400
UNKNOWN = {0x100070, 0x100074}        # what they are cannot be told from what they do
NO_OPS = {0x100058, 0x100078}                   # seen to change nothing: l.nop, or something with the same effect
L_NOP = 0x15000000

JUMPS = {'l.j': 0x00, 'l.jal': 0x01, 'l.bnf': 0x03, 'l.bf': 0x04}
WITH_NUMBER = {'l.addi': 0x27, 'l.andi': 0x29, 'l.ori': 0x2a}
SHIFTS = {'l.slli': 0, 'l.srli': 1}
THREE = {'l.add': 0, 'l.and': 3, 'l.or': 4, 'l.xor': 5}
COMPARES = {'eq': 0, 'ne': 1}


def number(text, bits, signed=False):
    n = int(text, 0)
    assert (-(1 << bits - 1) <= n < 1 << bits - 1) if signed else 0 <= n < 1 << bits, text
    return n & (1 << bits) - 1


def reg(text):
    assert re.fullmatch(r'r([12]?\d|3[01])', text), text
    return int(text[1:])


def encode(address, name, operands):
    a = operands.split(',') if operands else []
    if name in JUMPS:
        away = int(a[0], 16) - address
        assert away % 4 == 0 and len(a) == 1
        return JUMPS[name] << 26 | away >> 2 & 0x3ffffff
    if name == 'l.rfe':
        assert not a
        return 0x09 << 26
    if name == 'l.jr':
        return 0x11 << 26 | reg(a[0]) << 11
    if name == 'l.movhi':
        return 0x06 << 26 | reg(a[0]) << 21 | number(a[1], 16)
    if name in WITH_NUMBER:
        return WITH_NUMBER[name] << 26 | reg(a[0]) << 21 | reg(a[1]) << 16 | number(a[2], 16, name == 'l.addi')
    if name in SHIFTS:
        return 0x2e << 26 | reg(a[0]) << 21 | reg(a[1]) << 16 | SHIFTS[name] << 6 | number(a[2], 5)
    if name in THREE:
        return 0x38 << 26 | reg(a[0]) << 21 | reg(a[1]) << 16 | reg(a[2]) << 11 | THREE[name]
    if name.startswith('l.sf') and name.rstrip('i')[4:] in COMPARES:
        kind = COMPARES[name.rstrip('i')[4:]] << 21
        if name.endswith('i'):
            return 0x2f << 26 | kind | reg(a[0]) << 16 | number(a[1], 16, True)
        return 0x39 << 26 | kind | reg(a[0]) << 16 | reg(a[1]) << 11
    if name == 'l.lwz':
        offset, base = re.fullmatch(r'(-?\d+)\((r\d+)\)', a[1]).groups()
        return 0x21 << 26 | reg(a[0]) << 21 | reg(base) << 16 | number(offset, 16, True)
    if name == 'l.mfspr':
        return 0x2d << 26 | reg(a[0]) << 21 | reg(a[1]) << 16 | number(a[2], 16)
    if name in ('l.sw', 'l.mtspr'):
        if name == 'l.sw':
            offset, base = re.fullmatch(r'(-?\d+)\((r\d+)\)', a[0]).groups()
            code, n = 0x35, number(offset, 16, True)
            value = a[1]
        else:
            code, base, value, n = 0x30, a[0], a[1], number(a[2], 16)
        return code << 26 | (n >> 11) << 21 | reg(base) << 16 | reg(value) << 11 | n & 0x7ff
    raise ValueError(f'{address:x}: {name} {operands}')


def words():
    """(address, word or None, how sure, text) for the 256 words."""
    sys.path.insert(0, str(SOURCE))
    sys.dont_write_bytecode = True
    import cand
    found = []
    for line in (SOURCE / 'listing.txt').read_text().splitlines():
        m = re.fullmatch(r'(10[0-9a-f]{4})  (sure|likely|open) +(.*)', line)
        if not m:
            continue
        address, sure, text = int(m[1], 16), m[2], m[3]
        assert cand.C[address] == (text, {'sure': 'S', 'likely': 'L', 'open': 'O'}[sure]), f'listing.txt and cand.py differ at {address:x}'
        code = re.match(r'(l\.\w+)(?: (\S+))?', text)
        if address in UNKNOWN:
            assert not code
            found.append((address, None, sure, 'NOT KNOWN: ' + text))
        elif address in NO_OPS:
            assert not code
            found.append((address, L_NOP, sure, text))
        elif text.startswith('a zero word'):
            found.append((address, 0, sure, 'zero: l.j to itself'))
        else:
            found.append((address, encode(address, code[1], code[2]), sure, text))
    assert [w[0] for w in found] == list(range(BASE, BASE + SIZE, 4))
    return found


def source():
    lines = ['//! The hidden first KiB of the BootROM (re/bootrom-hidden.md), as instructions for the CPU to fetch. Loads read zeros there, as on the',
             '//! camera. MADE BY tools/hidden_rom.py from re/bootrom-hidden/listing.txt: change that, not this. Not a dump: each word is encoded',
             '//! from what it was seen to do on the camera.',
             '',
             '/// Stands for a word whose effect is not known: the emulator stops there. (Not an instruction of this CPU.)',
             'pub const UNKNOWN: u32 = 0xffff_ffff;',
             '',
             '#[rustfmt::skip]',
             f'pub static WORDS: [u32; {SIZE // 4}] = [']
    for address, word, sure, text in words():
        value = 'UNKNOWN,   ' if word is None else f'0x{word:08x},'
        lines.append(f'    {value} // {address:x} {"" if sure == "sure" else sure + ": "}{text}')
    return '\n'.join(lines + ['];', ''])


if __name__ == '__main__':
    if sys.argv[1:] == ['--check']:
        if OUT.read_text() != source():
            sys.exit(f'{OUT} is not what {SOURCE / "listing.txt"} gives: run emu/tools/hidden_rom.py')
    elif sys.argv[1:]:
        sys.exit(__doc__)
    else:
        OUT.write_text(source())
