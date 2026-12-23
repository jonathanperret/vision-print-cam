#!/usr/bin/env python3
"""The register checks (../../apx/tools/check_writes.py, check_disasm.py) run on the drive image. Host only.

Same checks, same rules, with these differences, set here and nowhere else:
  * the image is build/drive.elf;
  * the files that must write no register at all are the game's Rust files (lib.rs and core/) and photo.rs ;
    stock_loops.S is one of them
  * nothing else: the printer's writes come from apx's printhead.rs.

    python3 tools/p5check.py aggregate OUT.json EXPECT < trace     (as check_writes.py)
    python3 tools/p5check.py report --image RUNS.json...
    python3 tools/p5check.py phases RUNS.json...
    python3 tools/p5check.py list RUNS.json...
    python3 tools/p5check.py disasm [-v]                           (check_disasm.py)
"""
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
TOOLS = HERE.parent / 'apx' / 'tools'
sys.path.insert(0, str(TOOLS))
import check_writes as cw

ELF = HERE / 'build' / 'drive.elf'
SILENT = ('lib.rs', 'car.rs', 'city.rs', 'fixed.rs', 'game.rs', 'hud.rs', 'map.rs', 'palette.rs', 'postcard.rs', 'raster.rs', 'render.rs', 'traffic.rs',
          'photo.rs', 'stock_loops.S')
cw.IMAGE_ELF, cw.SILENT_FILES = ELF, SILENT

if __name__ == '__main__':
    a = sys.argv
    if len(a) >= 2 and a[1] == 'disasm':
        import check_disasm as cd
        cd.IMAGE_ELF, cd.SILENT_FILES = ELF, SILENT
        sys.argv = [str(TOOLS / 'check_disasm.py')] + a[2:]
        sys.exit(cd.main() if hasattr(cd, 'main') else 0)
    if len(a) == 4 and a[1] == 'aggregate':
        cw.aggregate(a[2], a[3])
    elif len(a) > 2 and a[1] == 'phases':
        sys.exit(cw.phases(a[2:]))
    elif len(a) > 2 and a[1] == 'list':
        cw.listing(a[2:])
    elif len(a) > 3 and a[1] == 'report' and a[2] == '--image':
        sys.exit(cw.report(a[3:]))
    else:
        sys.exit(__doc__)
