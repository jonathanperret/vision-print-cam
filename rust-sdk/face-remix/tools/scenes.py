#!/usr/bin/env python3
"""scenes/NAME.png (320 x 240, grey), each pixel doubled: the 640 x 480 PGM that the emulator's
sensors take.

    tools/scenes.py OUTDIR       writes OUTDIR/hopper.pgm and OUTDIR/collins.pgm"""
import sys
from pathlib import Path
from PIL import Image

for name in ('hopper', 'collins'):
    small = Image.open(Path(__file__).parent.parent / f'scenes/{name}.png').convert('L')
    large = small.resize((640, 480), Image.NEAREST)
    (Path(sys.argv[1]) / f'{name}.pgm').write_bytes(b'P5\n640 480\n255\n' + large.tobytes())
