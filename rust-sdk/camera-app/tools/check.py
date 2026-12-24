#!/usr/bin/env python3
"""../../devices/tools/p5check.py (the register checks) on this image. No flash driver is linked here; besides the card driver (its table
is there), two writers have their table below: the battery measurement (the SDK's battery.c) and the clock (apx's clock.rs). The print
head's cap is apx's `print-modes` one, 201 units, and the screen driver may write while the head's supply is on (below). Host only. Same arguments."""
import runpy
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE.parent / 'apx' / 'tools'))
import check_disasm
check_disasm.CAP = 201

p = runpy.run_path(str(HERE.parent / 'devices' / 'tools' / 'p5check.py'), run_name='p5')
g = p['report'].__globals__
g['HERE'], g['ELF'] = HERE, HERE / 'build' / 'camera-linked.elf'
g['SILENT'] = g['SILENT'] + ('photo.rs', 'settings.rs', 'setup.rs', 'store.rs', 'ui.rs', 'lang.rs')
del g['EXTRA']['spi.c']
g['EXTRA'].update({
    # this camera's stock firmware sets it at 0x02027690: the ADC's internal reference, channel 11
    'battery.c': {0x8868: 0x8000},
    # the power chip's bus, as stock 0x0202a854 and 0x0202a8dc: the claim bit, and the bytes (commands e0 f0 52 53 and their data: the
    # clock and its marker; no supply register, see clock.rs)
    'clock.rs': {0x88e0: 0x100, 0x88ec: 0xffffffff},
})
g['cw'].IMAGE_ELF, g['cw'].SILENT_FILES = g['ELF'], g['SILENT']
# The print's hook draws on the screen while the head's supply is on, between lines: the screen driver writes then too, held to
# its own registers and pins by tools/sdk_writes.txt (none of the head's or the motor's).
g['cw'].DURING_SUPPLY_FILES += ('display_st7789.c',)

a = sys.argv
if len(a) >= 2 and a[1] == 'disasm':
    # apx_battery_shutdown writes the saved bit back, which the listing does not show; the trace's table above still applies
    g['EXTRA']['battery.c'] = {0x8868: 0xffffffff}
    sys.exit(g['disasm'](a[2:]))
if len(a) == 4 and a[1] == 'aggregate':
    g['cw'].aggregate(a[2], a[3])
elif len(a) > 3 and a[1] == 'report' and a[2] == '--image':
    sys.exit(g['report'](a[3:]))
else:
    sys.exit(__doc__)
