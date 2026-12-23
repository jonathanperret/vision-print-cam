#!/usr/bin/env python3
"""Writes descriptor.h: the webcam's configuration descriptor as the camera sends it, and the same with endpoint 1 declared.

The original is cut from this camera's flash image (RAM 0x0206b510, `1908:3282`; re/usb-entry.md). The replacement adds
interface 4 with the two bulk endpoints that the firmware serves without declaring them. Its class is ff (vendor specific), not mass
storage, so that no macOS driver takes it and a program can open it without root.
"""
from pathlib import Path
HERE = Path(__file__).resolve().parent
flash = (HERE / '../../dumps/stock-flash.bin').read_bytes()
at = 0x0206B510 - 0x01FFDE00
old = flash[at:at + 348]
assert old[:9] == bytes.fromhex('09025c0104010080fa'), 'not the descriptor expected'
extra = bytes.fromhex('090404 0002 ff0000 00'.replace(' ', '')) + bytes.fromhex('07058102000201') + bytes.fromhex('07050102000201')
new = bytearray(old + extra)
new[2:4] = len(new).to_bytes(2, 'little')
new[4] = 5


def walk(b):
    i, n = 0, 0
    while i < len(b):
        assert b[i] >= 2 and i + b[i] <= len(b), i
        n += b[i + 1] == 4 and b[i + 3] == 0
        i += b[i]
    return n


assert walk(old) == 4 and walk(new) == 5


def c(name, b):
    rows = [', '.join(f'0x{v:02x}' for v in b[i:i + 16]) for i in range(0, len(b), 16)]
    return f'static const uint8_t {name}[{len(b)}] = {{\n    ' + ',\n    '.join(rows) + '\n};\n'


(HERE / 'descriptor.h').write_text('/* Written by gen_descriptor.py. */\n#include <stdint.h>\n' + c('kStockConfiguration', old) + c('kPatchedConfiguration', bytes(new)))
