#!/usr/bin/env python3
"""What GitHub's machines keep from one run to the next of the programs' builds: Cargo's folder (rust-sdk/target), each program's build/ and the game's.
Cargo and Make still decide what is built again. They go by the files' dates, which are those of the checkout: this makes old what has not changed since.

    tools/kept_builds.py key      two lines for GITHUB_OUTPUT: `compiler=`, a checksum of what must be the same for a build to be of any use, and `sources=`,
                                  one of all that is compiled
    tools/kept_builds.py old      after a build was put back: the files that are as they were for it get an old date, the others keep theirs
    tools/kept_builds.py keep     before it is kept: the list of the files it was made from (rust-sdk/target/made-from.txt)

A program made this way has the same bytes as one built from nothing. Runs of the checks started by hand, and the web page's, build from nothing."""
import hashlib
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / 'rust-sdk/target'
LIST = TARGET / 'made-from.txt'
# Cargo does not see a change of these: vpc is around the compiler and is the linker
COMPILER = re.compile(r'tools/vpc/(Cargo\.|src/)|rust-sdk/(launcher/kernel/src/elf\.rs|rust-toolchain\.toml|or1k-appotech-none\.json|\.cargo/)')
SOURCES = re.compile(r'(rust-sdk|doom)/(?!.*\.(md|sh|py)$)|tools/flash_image\.py$|dumps/stock-flash\.bin$')
MOST = 800 << 20        # Cargo never removes what is out of date: over this many bytes nothing is kept, and the next build starts from nothing
OLD = 1577836800        # 2020


def listed():
    """path -> its line of `git ls-files -s`: mode, checksum"""
    lines = subprocess.run(['git', 'ls-files', '-s', '-z'], cwd=ROOT, capture_output=True, check=True, text=True).stdout.split('\0')
    return {line.split('\t', 1)[1]: line for line in lines if line}


def checksum(files, which):
    return hashlib.sha256('\n'.join(line for path, line in sorted(files.items()) if which.match(path)).encode()).hexdigest()[:32]


def folders(paths):
    """folder -> the names in it: Cargo looks at the dates of folders too, which are new when a file has come or gone"""
    found = {}
    for path in paths:
        while '/' in path:
            path, name = path.rsplit('/', 1)
            found.setdefault(path, set()).add(name)
    return found


def make_old():
    if not LIST.exists():
        return print('no build was kept: from nothing')
    now = {p: l for p, l in listed().items() if SOURCES.match(p)}
    before = {line.split('\t', 1)[1]: line for line in LIST.read_text().split('\0') if line}
    same = [p for p, line in now.items() if before.get(p) == line]
    a, b = folders(before), folders(now)
    for path in [*same, *(f for f in b if a.get(f) == b[f])]:
        os.utime(ROOT / path, (OLD, OLD), follow_symlinks=False)
    # the compiler's own library, which each program's build includes: of the version that `compiler` is about, installed a moment ago
    sysroot = subprocess.run(['rustc', '--print', 'sysroot'], cwd=ROOT / 'rust-sdk', capture_output=True, check=True, text=True).stdout.strip()
    for folder, _, names in os.walk(Path(sysroot) / 'lib/rustlib/src'):
        for path in [folder, *(os.path.join(folder, n) for n in names)]:
            os.utime(path, (OLD, OLD), follow_symlinks=False)
    changed = sorted((now.keys() | before.keys()) - set(same))
    print(f'{len(same)} files as they were, {len(changed)} changed: {" ".join(changed[:20])}')


def keep():
    size = sum(f.stat().st_size for f in TARGET.rglob('*') if f.is_file())
    print(f'{size >> 20} MB in rust-sdk/target')
    if size > MOST:
        print('too much: not kept')
        shutil.rmtree(TARGET)
        TARGET.mkdir()
    else:
        LIST.write_text('\0'.join(line for path, line in listed().items() if SOURCES.match(path)))


if sys.argv[1:] == ['key']:
    files = listed()
    print(f'compiler={checksum(files, COMPILER)}\nsources={checksum(files, SOURCES)}')
elif sys.argv[1:] == ['old']:
    make_old()
elif sys.argv[1:] == ['keep']:
    keep()
else:
    sys.exit(__doc__)
