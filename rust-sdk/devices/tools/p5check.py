#!/usr/bin/env python3
"""photo-print's register checks (../../c-programs/photo-print/check_writes.py, check_disasm.py) run on the devices image. Host only.

As ../pd1000/tools/p5check.py, with the image and the Rust file names changed, and one addition: this image also links the SDK's flash
driver (spi.c) and card driver (sd.c), which the DOOM image that serves as reference never uses. Their writes are checked here against the
table EXTRA below (register -> bits they may change), then left out of what photo-print's checks compare with DOOM. Everything else photo-print
checks still sees them: the pins that must not move, the print head's pins, and what is written while the head's supply is on.

    python3 tools/p5check.py aggregate OUT.json EXPECT < trace     (as check_writes.py)
    python3 tools/p5check.py report --image RUNS.json... --doom DOOM.json...
    python3 tools/p5check.py phases RUNS.json...
    python3 tools/p5check.py disasm [-v]                           (check_disasm.py)
"""
import json
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
P5 = HERE.parent.parent / 'c-programs' / 'photo-print'
sys.path[:0] = [str(P5), str(HERE.parent / 'apx' / 'tools')]
import check_writes as cw
import rust_writes

ELF = HERE / 'build' / 'devices.elf'
SILENT = ('lib.rs', 'camera.rs', 'card.rs', 'display.rs', 'flash.rs', 'printer.rs', 'keys.rs', 'console.rs', 'time.rs', 'panic.rs', 'photo.c',
          'storage.c', 'fatfs_diskio.c', 'ff.c', 'ffunicode.c', 'stock_loops.S')
cw.IMAGE_ELF, cw.SILENT_FILES = ELF, SILENT
rust_writes.install(cw)      # the sensor's and the capture block's writes: apx's Rust files, in place of photo-print's C files

ALL = 0xffffffff
EXTRA = {
    # flash: the bits tools/camdump.py's reader (tools/flash-reader/flstub.py, INIT_UPD and INIT_WR) wrote on this camera. PA8 PA10 PA11
    'spi.c': {0x8850: 0xf0000000, 0x8844: 8, 0x8840: 1 << 20, 0x8344: 3 << 20, 0x8100: 0xd00, 0x8040: 0xd00, 0x8000: 0x400,
              **{r: ALL for r in (0x9000, 0x9004, 0x9008, 0x900c, *range(0x9244, 0x9280, 4))}},
    # card: sdboot/SD-PINS.md. PA0 PA1 PA2, one data line
    'sd.c': {0x8840: 1 << 22, 0x9280: 1 << 12, 0x8344: 1 << 16, 0x8100: 7, 0x8080: 7, 0x80c0: 7, 0x8000: 4, 0x8040: 6,
             **{r: ALL for r in range(0x9880, 0x98a0, 4)}},
}
cw.END_MAY_DIFFER[0] = cw.END_MAY_DIFFER.get(0, 0) | 7      # the card's pins stay with the SD controller, as under the stock firmware


def report(image, doom):
    names = cw.where(ELF, {pc for pcs in cw.load(image).values() for pc in pcs})
    problems, seen, kept = [], defaultdict(lambda: [0, 0]), []
    out = HERE / 'emu-out' / 'without-flash-and-card'
    out.mkdir(exist_ok=True)
    for path in image:
        data = json.loads(Path(path).read_text())
        for reg, pcs in data['writes'].items():
            for pc in list(pcs):
                file = names[int(pc, 16)][1]
                if file in EXTRA:
                    count, changed = pcs.pop(pc)[:2]
                    entry = seen[file, int(reg, 16)]
                    entry[0] += count
                    entry[1] |= changed
        data['writes'] = {r: p for r, p in data['writes'].items() if p}
        kept.append(out / Path(path).name)
        kept[-1].write_text(json.dumps(data))
    print('flash and card drivers: register, writes, bits changed, bits allowed')
    for (file, reg), (count, changed) in sorted(seen.items()):
        allowed = EXTRA[file].get(reg)
        ok = allowed is not None and not changed & ~allowed
        if not ok:
            problems.append((file, reg))
        print('  %-6s %04x %9d  %08x  %s' % (file, reg, count, changed, 'NOT IN THE TABLE' if allowed is None else '%08x%s' % (allowed, '' if ok else '  OUTSIDE')))
    if {file for file, reg in seen} != set(EXTRA):
        problems.append(('expected writes of both spi.c and sd.c',))
    print('flash and card problems: %s\n' % (problems or 'none'))
    return cw.report([str(p) for p in kept], doom) or bool(problems)


def disasm(args):
    import check_disasm as cd
    cd.IMAGE_ELF, cd.SILENT_FILES = ELF, SILENT
    whole, problems = cd.image, []

    def without(listing, elf):
        sites = whole(listing, elf)
        if elf != ELF:
            return sites
        print('0x. flash and card drivers')
        for pc, (name, file, target, value) in sorted(sites.items()):
            if file not in EXTRA:
                continue
            if target is None:
                print('  %08x %s (%s): computed target, seen by the write trace only' % (pc, name, file))
            else:
                allowed = EXTRA[file].get(target)
                bits = cd.M & ~value[1] if value[0] == target else cd.M
                if allowed is None or bits & ~allowed:
                    problems.append('%08x %s (%s): %04x bits %08x' % (pc, name, file, target, bits))
        print('  problems: %s\n' % (problems or 'none'))
        return {pc: s for pc, s in sites.items() if s[1] not in EXTRA}
    cd.image = without
    sys.argv = [str(P5 / 'check_disasm.py')] + args
    return cd.main() or bool(problems)


if __name__ == '__main__':
    a = sys.argv
    if len(a) >= 2 and a[1] == 'disasm':
        sys.exit(disasm(a[2:]))
    if len(a) == 4 and a[1] == 'aggregate':
        cw.aggregate(a[2], a[3])
    elif len(a) > 2 and a[1] == 'phases':
        sys.exit(cw.phases(a[2:]))
    elif len(a) > 4 and a[1] == 'report' and a[2] == '--image' and '--doom' in a:
        split = a.index('--doom')
        sys.exit(report(a[3:split], a[split + 1:]))
    else:
        sys.exit(__doc__)
