#!/usr/bin/env python3
"""The prints of ../src/rows.rs as the emulated head saw them.

    check_rows.py buffer FILE       the 54 lines of SHUTTER, as ../../apx/tools/check_head.py wants a page
    check_rows.py warm HEAD-LOG WARM COOL   PRINT: the thermistor falls to another band at WARM (emulated
                                    seconds) and is back at COOL: the pulses get shorter, never longer again
"""
import sys


def pulses(path):
    """(time, length in us, dots) of each"""
    for line in open(path):
        if line.startswith('S '):
            _, t, us, _, _, dots = line.split()
            yield float(t), float(us), bin(int(dots, 16)).count('1')


if sys.argv[1] == 'buffer':
    grey = bytes((line * 5 + dot * 3) & 255 for dot in range(384) for line in range(54))
    open(sys.argv[2], 'wb').write(grey)
else:
    warm, cool = map(float, sys.argv[3:5])
    parts = [[], [], []]
    for t, us, dots in pulses(sys.argv[2]):
        # nothing is asked of the lines around the two changes: the reading follows a line
        for n, (start, end) in enumerate([(0, warm), (warm + .05, cool), (cool + .05, 1e9)]):
            if start <= t < end:
                parts[n].append(us / (96 + (dots >> 3)))
    lengths = [(min(p), max(p)) if p else (0, 0) for p in parts]
    first, second, third = lengths
    good = all(parts) and second[1] < first[0] and third[1] <= second[1] * 1.001
    text = ', '.join('%.3f..%.3f' % part for part in lengths)
    print('rows: %s: us a unit of a cool head: %s' % ('as expected' if good else 'PROBLEM', text))
