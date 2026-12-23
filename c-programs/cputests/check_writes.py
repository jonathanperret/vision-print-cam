#!/usr/bin/env python3
"""Runs all four sets of jobs in the emulator with a trace of register writes and checks that no pin, flash or interrupt register moves.
Uses ../irqtests/printer1-writes.json, the write list of printer1 (an earlier image that ran on the camera)."""
import json, os, subprocess, sys, tempfile
from pathlib import Path
import run
KEEP = {0: 0x0088, 1: 0x0063, 3: 0xa001, 4: 0x8c00}         # as ../irqtests/check.py: printer, lamp, PA7 and PE15 pins
MINE = {0x18, 0x50, 0x40, 0x1814, 0x2000, 0x2008, 0x4800, 0x9828, 0x9830, 0x9834, 0x9838}      # 0x1814: data cache, write back and drop (the SDK's apx_cache_flush_range); 0x2008 = 0: instruction cache, as the SDK's app_launch.c
other = set(json.loads((run.HERE / '../irqtests/printer1-writes.json').read_text()))
SETS = ('speed', 'values', 'faults', 'optional')
if len(sys.argv) < 2:
    sys.exit(max(p.wait() for p in [subprocess.Popen([sys.executable, __file__, name]) for name in SETS]))      # at the same time
bad = 0
for name in sys.argv[1:]:
    run.jobs.clear(); getattr(run, name)()
    with tempfile.TemporaryDirectory() as d:
        jobs = Path(d) / 'jobs'; jobs.write_bytes(run.pack(run.jobs, run.assemble(run.jobs)))
        out = subprocess.run([run.ROOT / 'emu/target/release/vpcemu', run.HERE / 'build/CPUTESTS.APX', '--ram-at', f'1:{run.JOBS:x}:{jobs}', '--timer3', '--seconds', '9', '-v'],
                             capture_output=True, text=True, env={**os.environ, 'VPCEMU_IRQ': 'on', 'VPCEMU_WTRACE': '/dev/stdout'})
    problems, seen = set(), set()
    for line in out.stdout.splitlines():
        p = line.split(); reg, old, new = (int(x, 16) for x in p[2:5]); seen.add(reg)
        if reg not in MINE and f'{reg:04x}' not in other: problems.add(f'{reg:04x} written, not by printer1')
        if 0x8000 <= reg <= 0x83ff and not 0x8340 <= reg < 0x8380:
            if (old ^ new) & KEEP.get((reg & 0x3f) >> 2, 0): problems.add(f'{reg:04x}: a printer, lamp or PE15 pin bit changed')
            if reg in (0x8000, 0x8080, 0x81c0) and new & ~old & 0x200: problems.add(f'{reg:04x}: PA9 rose')
        if 0x9000 <= reg <= 0x900c or 0x9244 <= reg <= 0x927c: problems.add(f'{reg:04x}: flash controller')
        if reg == 0x4800 and new: problems.add('4800: an interrupt line enabled')
    finished = f'{len(run.jobs)} of {len(run.jobs)} jobs' in out.stderr
    print(f'{name}: {len(run.jobs)} jobs, {"all done" if finished else "NOT FINISHED"}, {len(seen)} registers written, ' + ('; '.join(sorted(problems)) or 'only what is allowed'))
    bad += bool(problems) or not finished
sys.exit(bad != 0)
