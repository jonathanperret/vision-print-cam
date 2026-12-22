#!/usr/bin/env python3
"""Pack a build as the boot hook's 0:/APPS/BOOT.APX: appotech-sdk/tools/pack_app.py's .apx, with the image's cold-boot entry
(apx_spi_entry, the manifest's spi_entry) in the header's first reserved word, and the header CRC recomputed. The hook enters
there, so the SDK runs its cold-boot preparation (power chip, buffers, clock) as for a flash boot. Loaders that do not know the
field (apx_app_launch, sd-boot) still accept the file: the CRC covers the reserved words without interpreting them.

    python3 pack_boot.py BUILD/NAME.manifest.json OUT.APX
"""
import json, struct, sys, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
import os
# the SDK checkout: APPOTECH_SDK, else the repository's submodule
sys.path.insert(0, str(Path(os.environ.get('APPOTECH_SDK', HERE.parents[1] / 'appotech-sdk')) / 'tools'))
import pack_app

HEADER = struct.Struct('<6I32s24s4I')


def main(manifest_path: Path, out: Path):
    manifest = json.loads(manifest_path.read_text())
    spi = manifest.get('spi_entry')
    if not isinstance(spi, int) or spi & 3:
        raise SystemExit(f'{manifest_path}: no spi_entry (an SDK build with apx_spi_entry in startup.S is needed)')
    pack_app.pack(manifest_path, out)
    blob = bytearray(out.read_bytes())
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
    print(json.dumps({'output': str(out), 'bytes': len(blob), 'entry': hex(f[3]), 'spi_entry': hex(spi), 'board': manifest['board'],
                      'build_id': manifest['build_id']}, indent=2))


if __name__ == '__main__':
    if len(sys.argv) != 3: sys.exit(__doc__)
    main(Path(sys.argv[1]), Path(sys.argv[2]))
