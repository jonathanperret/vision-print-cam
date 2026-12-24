#!/usr/bin/env python3
"""Checks the sound of audio.elf:  vpcemu build/audio.elf --seconds 16 --wav OUT.wav; check.py OUT.wav
The ramps (1 to 1000 and again) must be whole, the synthesiser's tone of 440 Hz."""
import struct
import sys

data = open(sys.argv[1], "rb").read()[44:]
s = struct.unpack("<%dh" % (len(data) // 2), data)


def runs(least):
    """(start, length) of the stretches without `least` zeros in a row."""
    start = zeros = None
    for i, v in enumerate(s + (0,) * least):
        if v:
            start, zeros = i if start is None else start, 0
        elif start is not None:
            zeros += 1
            if zeros == least:
                yield start, i - least + 1 - start
                start = None


found = list(runs(4))
ramps = [(a, n) for a, n in found if s[a] <= 1000 and all(s[i + 1] == s[i] % 1000 + 1 for i in range(a, a + n - 1))]
others = [r for r in found if r not in ramps]
print("ramps:", [(n, s[a]) for a, n in ramps])
for a, n in others:
    # the first second of a held tone
    part = s[a : a + 16000]
    rises = [i for i in range(1, len(part)) if part[i - 1] < 0 <= part[i]]
    periods = [y - x for x, y in zip(rises, rises[1:])]
    print("other: %d samples from %d, highest %d" % (n, a, max(map(abs, s[a : a + n]))),
          "%.2f Hz, periods %d..%d" % (16000 * len(periods) / (rises[-1] - rises[0]), min(periods), max(periods)) if len(periods) > 2 else "")
lengths = [n for _, n in ramps]
assert lengths[:3] == [512] * 3 and lengths[3] == 32256 and len(others) == 1, lengths
assert sum(lengths[-2:]) == 20000, lengths
print("sound: good")
