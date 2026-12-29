#!/usr/bin/env python3
"""The starter's steps from the RAM, writing nothing: makes a program file that holds the starter where the BootROM would have put it from the
flash, chooser included (entered as from the jump at the stock entry) and a program's file at 0x02270000, where the starter built with `from-ram` reads it instead of the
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
PRELUDE = 0x02010c00                            # src/main.rs, `.rehearsal`: then the first instructions, and from them the chooser


def main():
    program, out = map(Path, sys.argv[1:])
    starter = bytearray(flash_image.starter_place(flash_image.STARTER))
    prelude = [data for at, data, _ in program_file.load(flash_image.STARTER)[3] if at == PRELUDE]
    if flash_image.REHEARSAL not in starter or len(prelude) != 1:
        sys.exit(f'{flash_image.STARTER}: not built with --features from-ram')
    loaded = 0x02000000 + flash_image.STARTER_AT - flash_image.LOADED_AT
    starter[PRELUDE - loaded:PRELUDE - loaded + len(prelude[0])] = prelude[0]
    data = flash_image.bare(program)
    data += bytes(-len(data) % 4096)
    if IN_RAM + len(data) > IN_RAM_END:
        sys.exit(f'{program}: too big')
    flash_image.check_top(program, IN_RAM)
    _, build, _, _ = program_file.load(flash_image.STARTER)
    pieces = [(loaded, bytes(starter), len(starter), 7), (IN_RAM, data, len(data), 6)]
    blob = program_file.build(PRELUDE, 0, pieces, build)
    program_file.parse(blob)
    out.write_bytes(blob)
    program_file.show(out)


if __name__ == '__main__':
    main()
