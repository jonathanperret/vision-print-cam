#!/usr/bin/env python3
"""Runs build/card.elf in the emulator on several cards, and has the volumes it leaves read and checked. Host only.
    cargo build && python3 check.py"""
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
OUT = HERE / 'build'
FILES = {'/TEST/a big file with a long name.bin': 1 << 20, '/TEST/été.txt': None, '/TEST/LOG.TXT': None, '/moved.jpg': 1000,
         **{f'/TEST/photo number {n}.jpg': n * 100 for n in range(11, 20)}}


def image(test, path):
    # from the repository's folder: rust-sdk's Cargo settings are the camera's
    r = subprocess.run(['cargo', 'test', '-q', '--manifest-path', 'rust-sdk/fat/Cargo.toml', '--test', 'image', '--', '--ignored', '--nocapture', '--exact', test],
                       cwd=ROOT, env={**os.environ, 'FAT_IMAGE': str(path)}, capture_output=True, text=True)
    return r.returncode == 0, r.stdout + r.stderr


bad = 0
for name, options in {'new': [], 'fat32': [], 'exfat': [], 'slow, failing': ['--sd-busy', '300', '--sd-fail', '50'], 'taken out': ['--sd-eject', '0.2'], 'none': None}.items():
    card, after = OUT / 'card.img', OUT / 'card-out.img'
    after.unlink(missing_ok=True)
    if name in ('fat32', 'exfat'):
        ok, text = image('make_' + name, card)
        assert ok, text
    else:
        card.write_bytes(b'')
        os.truncate(card, 100 << 20)
    sd = [] if options is None else ['--sd', card, '--sd-out', after, *options]
    log = subprocess.run([ROOT / 'emu/target/release/vpcemu', OUT / 'card.elf', '--root', '.', '--seconds', '60', *sd], capture_output=True, text=True, cwd=HERE)
    log = log.stdout + log.stderr
    ended = 'jumped to the BootROM' in log and 'PANIC' not in log
    if name == 'none':
        good = ended and 'card: NoCard' in log
    elif name == 'taken out':
        good = ended and re.search('card: (NoCard|Io)', log) is not None
    else:
        ok, text = image('read', after)
        found = dict(line.rsplit(' ', 1) for line in text.splitlines() if line.startswith('/'))
        good = ended and 'card: done' in log and ok and found.pop('/TEST', '') == '/' and found.keys() == FILES.keys()
        good = good and all(size is None or found[f] == str(size) for f, size in FILES.items()) and found['/TEST/LOG.TXT'] == str(int(found['/TEST/été.txt']) - 1500)
        log += text
    print('ok  ' if good else 'FAIL', name)
    if not good or '-v' in sys.argv:
        print(log)
    bad += not good
sys.exit(bad > 0)
