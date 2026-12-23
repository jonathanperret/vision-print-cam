#!/usr/bin/env python3
"""Compare what the emulator copy's invented sensors received (VPCEMU_SENSOR_LOG) with the stock sequence. Host only.

    python3 check_sensor_log.py emu-out/preview-present.sensors.txt

For every sensor start the log must hold, in this order and with nothing else: the 349 register/value pairs of the ID 39 table at flash
0x7f6bc of ../../dumps/stock-flash.bin (read here from the dump, independently of gen_tables.py), register 31 = 07 for sensor 0 or 03 for
sensor 1 (stock 0x020496f4), then fd = 01, 47 = 00, 48 = 00, 49 = 00 (stock 0x02048cd4..0x02048d44). Also: 10 ms or more between the first
and the second pair (stock 0x020494a4), and 400 ms or more between the orientation write and the first effect write (stock 0x02049634).
Both less one tick of the 32768 Hz clock: the SDK's apx_delay_ms counts whole ticks, so a delay begun in the middle of one ends up to 30 us
early (9.999 ms seen on 2026-12-23).
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
TICK = 1 / 32768


def main():
    flash = (ROOT / 'dumps' / 'stock-flash.bin').read_bytes()
    table = flash[0x7f6bc:0x7f6bc + 700]
    assert table[698:700] == b'\xff\xff' and b'\xff\xff' not in [table[k:k + 2] for k in range(0, 698, 2)]
    pairs = [(table[k], table[k + 1]) for k in range(0, 698, 2)]
    lines = [l.split() for l in Path(sys.argv[1]).read_text().split('\n') if l.strip()]
    writes = [(float(t), int(s), int(r, 16), int(v, 16)) for t, s, r, v in lines]
    step = len(pairs) + 5
    problems = []
    if not writes or len(writes) % step: problems.append('%d writes: not a multiple of %d' % (len(writes), step))
    starts = 0
    for k in range(0, len(writes) - step + 1, step):
        block = writes[k:k + step]; sensor = block[0][1]; starts += 1
        expected = pairs + [(0x31, 0x07 if sensor == 0 else 0x03), (0xfd, 0x01), (0x47, 0x00), (0x48, 0x00), (0x49, 0x00)]
        got = [(r, v) for t, s, r, v in block]
        if any(s != sensor for t, s, r, v in block): problems.append('start %d: writes to both sensors' % starts)
        if got != expected:
            first = next(i for i in range(step) if got[i] != expected[i])
            problems.append('start %d (sensor %d): write %d is %02x=%02x, expected %02x=%02x' % (starts, sensor, first, *got[first], *expected[first]))
        gap1, gap2 = block[1][0] - block[0][0], block[len(pairs) + 1][0] - block[len(pairs)][0]
        if gap1 < 0.010 - TICK: problems.append('start %d: %.6f s between the first two pairs' % (starts, gap1))
        if gap2 < 0.400 - TICK: problems.append('start %d: %.4f s between orientation and effect' % (starts, gap2))
        print('start %d: sensor %d, %d writes in %.3f s, table as in the dump, orientation %02x, 10 ms gap %.4f s, 400 ms gap %.4f s' %
              (starts, sensor, step, block[-1][0] - block[0][0], got[len(pairs)][1], gap1, gap2))
    print('%s: %d sensor start(s); problems: %s' % (sys.argv[1], starts, 'none' if not problems else ''))
    for p in problems: print('  ' + p)
    return 1 if problems else 0


if __name__ == '__main__':
    sys.exit(main())
