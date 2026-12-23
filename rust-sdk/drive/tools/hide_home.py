#!/usr/bin/env python3
"""Take the builder's folders out of an ELF that goes into Git, as ../devices/tools/hide_home.py: panic messages and debug information
hold source paths. /Users/NAME, /home/NAME and /root become the same number of x, so nothing moves. Host only.
    python3 tools/hide_home.py FILE.elf"""
import re
import sys
from pathlib import Path

path = Path(sys.argv[1])
data, n = re.subn(rb'/(?:(Users|home)/([A-Za-z0-9._-]+)|root)(?=/)', lambda m: (b'/%s/' % m[1] + b'x' * len(m[2])) if m[1] else b'/xxxx', path.read_bytes())
path.write_bytes(data)
print(f'{path.name}: home folder hidden in {n} places')
