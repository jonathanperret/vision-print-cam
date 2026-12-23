#!/usr/bin/env python3
"""Make the boot hook's 0:/APPS/BOOT.APX from a program's .APX file: adds the cold-boot entry (the symbol apx_spi_entry of its ELF) in
the header's first reserved word and recomputes the header CRC. The hook enters there, so the SDK runs its cold-boot preparation
(power chip, buffers, clock) as for a flash boot. Loaders that do not know the field (apx_app_launch, sd-boot) still accept the
file: the CRC covers the reserved words without interpreting them.

    ../../.venv/bin/python pack_boot.py ../build/SDBOOT.APX ../build/sd-boot.elf BOOT.APX         (needs pyelftools)
"""
import json, struct, sys, zlib
from pathlib import Path
from elftools.elf.elffile import ELFFile

HEADER = struct.Struct('<6I32s24s4I')


def main(apx: Path, elf: Path, out: Path):
    with elf.open('rb') as f:
        symbols = ELFFile(f).get_section_by_name('.symtab').get_symbol_by_name('apx_spi_entry')
        if not symbols:
            raise SystemExit(f'{elf}: no apx_spi_entry (an SDK build with it in startup.S is needed)')
        spi = symbols[0]['st_value']
    blob = bytearray(apx.read_bytes())
    f = list(HEADER.unpack_from(blob, 0))
    if f[10] != 0 or f[11] != 0:
        raise SystemExit('reserved words already used')
    windows, segments = f[4], f[5]
    f[10] = spi                       # reserved[0]
    f[9] = 0                          # header_crc
    tables = bytes(blob[HEADER.size:HEADER.size + 8 * windows + 20 * segments])
    f[9] = zlib.crc32(HEADER.pack(*f) + tables)
    HEADER.pack_into(blob, 0, *f)
    out.write_bytes(blob)
    print(json.dumps({'output': str(out), 'bytes': len(blob), 'entry': hex(f[3]), 'spi_entry': hex(spi)}))


if __name__ == '__main__':
    if len(sys.argv) != 4: sys.exit(__doc__)
    main(*map(Path, sys.argv[1:]))
