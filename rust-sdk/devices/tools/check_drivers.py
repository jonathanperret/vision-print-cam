#!/usr/bin/env python3
"""What drivers.elf played and left on the card, for run_emu_checks.sh. Host only."""
import re
import struct
import sys
import zlib

from check_cards import OUT, Fat32

bad = []
for session in 'drivers', 'drivers-bad':
    before, after = (OUT / 'card.img').read_bytes(), (OUT / f'{session}-after.img').read_bytes()
    said = re.findall(r'drivers: sectors (\w+)', (OUT / f'{session}.log').read_text(errors='replace'))
    if len(said) != 3 or zlib.crc32(after[-512 * 512:]) != int(said[-1], 16):
        bad.append(f'{session}: the last 512 sectors')
    if session == 'drivers' and after[:-512 * 512] != before[:-512 * 512]:
        bad.append(f'{session}: another sector was written')
if Fat32(OUT / 'drivers-bad-after.img').files().get('/OPEN.TXT') != b'written before the end':
    bad.append('the file left open')

# the sound: ramps from 1 to 1000 and again, at 16000 a second (the file's rate, the first played); the blocks at the two other rates are not whole ramps here
raw = (OUT / 'drivers.wav').read_bytes()[44:]
samples = struct.unpack(f'<{len(raw) // 2}h', raw)
ramps, start = [], None
for i, value in enumerate(samples + (0,)):
    if start is not None and value != samples[i - 1] % 1000 + 1:
        ramps.append(i - start)
        start = None
    if start is None and value == 1:
        start = i
ramps = [n for n in ramps if n > 100]
if ramps != [512, 16 * 512]:
    bad.append(f'the speaker: ramps of {ramps} samples')
print('drivers: card and sound', '; '.join(bad) or 'as expected')
sys.exit(1 if bad else 0)
