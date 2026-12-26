#!/usr/bin/env python3
"""The starter's steps from the RAM, writing nothing: makes a program file that holds the starter where the BootROM would have put it from the
flash (entered where the jump leads) and a program's file at 0x02270000, where the starter built with `from-ram` reads it instead of the
flash. Files only.

    (touch rust-sdk/flashboot/src/main.rs && cd rust-sdk/flashboot && cargo build --features from-ram)
    python3 rust-sdk/flashboot/rehearsal.py rust-sdk/camera-app/build/camera.elf OUT.elf
    touch rust-sdk/flashboot/src/main.rs; cargo vpc build flashboot      back to the starter for the flash (tools/flash_image.py refuses the other)
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
import flash_image
import program_file

# above the memory of the program that is loaded (the camera application's ends at 0x0224f000), below the starter's pictures; as in src/load.rs
IN_RAM, IN_RAM_END = 0x02270000, flash_image.PROGRAM_TOP
MARK = b'FLASHBOOT: rehearsal'


def main():
    program, out = map(Path, sys.argv[1:])
    parts = flash_image.starter_pieces(flash_image.STARTER)
    if not any(MARK in data for _, data in parts):
        sys.exit(f'{flash_image.STARTER}: not built with --features from-ram')
    data = flash_image.bare(program)
    data += bytes(-len(data) % 4096)
    if IN_RAM + len(data) > IN_RAM_END:
        sys.exit(f'{program}: too big')
    flash_image.check_top(program, IN_RAM)
    _, build, _, _ = program_file.load(flash_image.STARTER)
    place = lambda at: 0x02000000 + at - flash_image.LOADED_AT
    pieces = [(place(at), data, len(data), 7) for at, data in parts if data] + [(IN_RAM, data, len(data), 6)]
    blob = program_file.build(place(flash_image.FIRST_AT), 0, pieces, build)
    program_file.parse(blob)
    out.write_bytes(blob)
    program_file.show(out)


if __name__ == '__main__':
    main()
