#!/usr/bin/env python3
"""The starter's steps from the RAM, writing nothing: makes a program file that holds the starter as it would lie in the flash (entered at
0x02000418, as the stock bootstrap does) and a packed program at 0x02180000, where the starter built with `from-ram` reads it instead of
the flash. M held at its start still loads the stock firmware from the real flash, checks it and enters it; whether it runs from there, with no
bootstrap before it, is not known (in the emulator it does not). Files only.

    (cd rust-sdk/flashboot && cargo build --features from-ram)
    python3 rust-sdk/flashboot/rehearsal.py rust-sdk/camera-app/build/camera.elf OUT.elf
    cargo vpc build flashboot                       back to the starter for the flash (tools/flash_image.py refuses the other one)
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import flash_image
import program_file

IN_RAM, IN_RAM_END = 0x02180000, 0x02280000
MARK = b'FLASHBOOT: rehearsal'


def main():
    program, out = map(Path, sys.argv[1:])
    head = flash_image.starter_bytes(flash_image.STARTER)
    if MARK not in head:
        sys.exit(f'{flash_image.STARTER}: not built with --features from-ram')
    data = flash_image.packed(program.read_bytes())
    data += bytes(-len(data) % 4096)
    if IN_RAM + len(data) > IN_RAM_END:
        sys.exit(f'{program}: too big')
    _, build, _, _ = program_file.load(flash_image.STARTER)
    pieces = [(flash_image.STOCK_ENTRY, head, len(head), 7), (IN_RAM, data, len(data), 6)]
    blob = program_file.build(flash_image.STOCK_ENTRY, 0, pieces, build)
    program_file.parse(blob)
    out.write_bytes(blob)
    program_file.show(out)


if __name__ == '__main__':
    main()
