#!/usr/bin/env python3
"""Take the builder's home folder out of an ELF that goes into Git: panic messages and debug information hold source paths, some of them
from prebuilt libraries, which no compiler flag reaches. Each /Users/NAME or /home/NAME of the person building becomes /home/xxx... of the
same length, so nothing moves. Host only.   python3 tools/hide_home.py FILE.elf"""
import re
import sys
from pathlib import Path

home = str(Path.home())
if re.fullmatch(r'/(Users|home)/[^/]+', home) and len(home) > 6:
    path = Path(sys.argv[1])
    data = path.read_bytes()
    n = data.count(home.encode() + b'/')
    path.write_bytes(data.replace(home.encode() + b'/', ('/home/' + 'x' * (len(home) - 6) + '/').encode()))
    print(f'{path.name}: home folder hidden in {n} places')
