#!/usr/bin/env python3
"""A flash image that starts one of our programs with nothing before it but the camera's BootROM and bootstrap. For the emulator's tests only:
    mkcoldboot.py PROGRAM.elf OUT.bin [WORD]        with WORD (hex): r7 = 'SPIB' and r8 = WORD, as the flash's starter enters a program
    vpcemu --flash OUT.bin --guard-boot --seconds 5
The stock header and bootstrap (sectors 0 to 16) are kept but for the number of sectors to load. They call 0x02000418: a copier is there, which goes
to the on-chip RAM and moves the program to 0x02000000. Not an image to put in a camera (re/flash-replacement.md is about that one)."""
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RAM, ENTRY, AT = 0x02000000, 0x418, 0x1000
COPIER = '''
    .nodelay
    l.movhi r3, hi(0x02000418)          # itself to 0x3500
    l.ori   r3, r3, lo(0x02000418)
    l.ori   r4, r0, 0x3500
    l.addi  r5, r0, 64
1:  l.lwz   r6, 0(r3)
    l.sw    0(r4), r6
    l.addi  r3, r3, 4
    l.addi  r4, r4, 4
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    1b
    l.ori   r4, r0, 0x3500 + (2f - .Lstart)
    l.jr    r4
2:  l.movhi r3, hi(0x02001000)
    l.movhi r4, 0x0200
    l.ori   r3, r3, lo(0x02001000)
    l.movhi r5, %d
    l.ori   r5, r5, %d
3:  l.lwz   r6, 0(r3)
    l.sw    0(r4), r6
    l.addi  r3, r3, 4
    l.addi  r4, r4, 4
    l.addi  r5, r5, -1
    l.sfnei r5, 0
    l.bf    3b
    l.movhi r4, %d
    l.ori   r4, r4, %d
    l.movhi r7, %d
    l.ori   r7, r7, %d
    l.movhi r8, %d
    l.ori   r8, r8, %d
    l.jr    r4
'''


def assemble(source):
    tool = str((ROOT / 'rust-sdk/toolchain/gcc-install/or1k-appotech-elf/bin/ld').resolve())[:-2]
    with tempfile.TemporaryDirectory() as folder:
        o, b = folder + '/a.o', folder + '/a.bin'
        subprocess.run([tool + 'as', '-o', o], input=source, text=True, check=True)
        subprocess.run([tool + 'objcopy', '-O', 'binary', '-j', '.text', o, b], check=True)
        big = Path(b).read_bytes()
    return b''.join(big[i:i + 4][::-1] for i in range(0, len(big), 4))


def main():
    elf = Path(sys.argv[1]).read_bytes()
    assert elf[:6] == b'\x7fELF\x01\x01', 'not one of our program files'
    entry, phoff = struct.unpack_from('<II', elf, 24)
    size, count = struct.unpack_from('<HH', elf, 42)
    flat = bytearray()
    for i in range(count):
        kind, at, address, _, length, _ = struct.unpack_from('<6I', elf, phoff + i * size)
        if kind != 1 or not length:
            continue
        end = address - RAM + length
        assert 0 <= address - RAM and end < 0x180000, f'a piece at {address:#x}'
        flat.extend(bytes(max(0, end - len(flat))))
        flat[address - RAM:end] = elf[at:at + length]
    flat.extend(bytes(-len(flat) % 4))
    words = len(flat) // 4
    word = int(sys.argv[3], 16) if len(sys.argv) > 3 else None
    starter = (0, 0, 0, 0) if word is None else (0x5350, 0x4942, word >> 16, word & 0xffff)
    code = assemble('.Lstart:\n' + COPIER % (words >> 16, words & 0xffff, entry >> 16, entry & 0xffff, *starter))
    assert len(code) <= 256
    body = bytes(ENTRY) + code
    body += bytes(AT - len(body)) + flat
    body += bytes(-len(body) % 512)
    flash = bytearray((ROOT / 'dumps/stock-flash.bin').read_bytes())
    struct.pack_into('<I', flash, 0x28, len(body) // 512)
    if not flash[10] & 4:                               # the header's own sum
        print('note: the header has a sum, not redone')
    assert 0x2200 + len(body) <= 0x1f8000, 'too big'
    flash[0x2200:0x2200 + len(body)] = body
    Path(sys.argv[2]).write_bytes(flash)
    print(f'{sys.argv[2]}: {len(flat)} bytes of program, entry {entry:#x}')


main()
