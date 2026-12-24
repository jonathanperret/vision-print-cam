#!/usr/bin/env python3
"""Runs build/sd.elf in the emulator on several cards, and compares what is in the card's image afterwards. Host only.
    cargo build && python3 check.py"""
import random
import re
import subprocess
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
EMU = HERE.parents[3] / 'emu/target/release/vpcemu'
OUT = HERE / 'build'
CARDS = {'plain': [], 'old': ['--sd-old', '1'], 'slow': ['--sd-busy', '700'], 'failing': ['--sd-fail', '37'], 'old, slow, failing': ['--sd-old', '1', '--sd-busy', '300', '--sd-fail', '50'],
         'taken out': ['--sd-eject', '{late}'], 'taken out early': ['--sd-eject', '0.3'], 'none': None}
bad = 0
image = random.Random(1).randbytes(4 << 20)
(OUT / 'card.img').write_bytes(image)
late = 0
for name, options in CARDS.items():
    if sys.argv[1:] and sys.argv[1] != '-v' and name not in ('plain', sys.argv[1]):
        continue
    out = OUT / 'card-out.img'
    out.unlink(missing_ok=True)
    card = [] if options is None else ['--sd', OUT / 'card.img', '--sd-out', out, *(o.format(late=late) for o in options)]
    log = subprocess.run([EMU, OUT / 'sd.elf', '--root', '.', '--seconds', '60', *card], capture_output=True, text=True, cwd=HERE)
    log = log.stdout + log.stderr
    lines = re.findall(r'\[uart +([\d.]+)s\] (.*)', log)
    text = '\n'.join(line for _, line in lines)
    after = re.findall('after: (.*)', text)
    if name == 'none':
        good = 'sd: NoCard' in text and 'jumped to the BootROM' in log
    elif name == 'taken out early':
        good = 'PANIC: ' in text and 'Io' in text
    else:
        good = 'sd: done' in text and 'pins as before: true' in text and after and 'PANIC' not in text and 'while the card is busy' not in log
        left = out.read_bytes() if out.exists() else image
        good = good and zlib.crc32(left[-512 * 512:]) == int(after[-1], 16) and left[256 * 512:-512 * 512] == image[256 * 512:-512 * 512]
        good = good and ('removed: Io, 0 sectors; then Err(NoCard), Err(NoCard), Err(NoCard)' in text) == (name == 'taken out')
    if name == 'plain':
        late = next(float(t) for t, line in lines if line == 'sd: done') + 1
    print('ok  ' if good else 'FAIL', name, *re.findall('film: .*', text))
    if not good or '-v' in sys.argv:
        print(log)
    bad += not good
sys.exit(bad > 0)
