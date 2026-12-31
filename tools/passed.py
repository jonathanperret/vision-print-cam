#!/usr/bin/env python3
"""Which suites of tools/checks.sh need no new run on GitHub: those that passed with exactly what they would be given now. The emulator waits for nothing and invents
nothing twice, and the same sources give the same programs: the result would be the same.

    tools/passed.py fetch                       what passed in the last runs, from their artifacts `passed-N`, into checks-out/passed-before/
    tools/passed.py key SUITE [PROGRAM...]      the checksum of all that the suite is given; PROGRAMs: what it runs, already built
    tools/passed.py key --files SUITE           instead, the files that count

EVERY file in Git counts, but for two kinds: notes (NOTES, below), and what only the compiler reads of a program or library (its .rs, src/, ...) that is not
among the suite's own (OWN): of those, what counts is the program built from them. So a file nobody thought of makes a suite run again, and never the
opposite. A suite that compiles something by itself, or reads sources, has their folders in OWN."""
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'checks-out'
DAYS = 14       # an older result does not count: everything is run again now and then
RUNS = 15       # how many runs back
NOTES = re.compile(r'docs/(history|agents)/|\.github/|LICENSE$|(AGENTS|CLAUDE|README)\.md$|re/.*\.md$|rust-sdk/(?!kernel/)[^/]+/README\.md$')
COMPILED = re.compile(r'\.(rs|S|ld|lock)$|/Cargo\.toml$|/(src|core|host)/')
ALWAYS = 'rust-sdk/kernel/'        # part of it is in the emulator and in vpc
LIBRARIES = {'apx', 'jt5295', 'fat', 'splash'}
OWN = {
    'devices': {'devices'} | LIBRARIES,             # compiles parts of apx for the computer, builds media and drivers
    'flashboot': {'flashboot'} | LIBRARIES,         # builds the starter in two ways
    'flashwrite': {'flashwrite'} | LIBRARIES,       # builds the installer and the restorer
    'kernel': {'kernel'} | LIBRARIES,               # builds the kernel
    'camera-app': {'camera-app'}, 'camera-live': {'camera-app'}, 'cold': {'jt5295'}, 'sdk-examples': {'examples'},
    'demo': {'demo'}, 'drive': {'drive'}, 'windup': {'windup'}, 'pagaille': {'pagaille'}, 'pd1000': {'pd1000'},
    'panorama': {'panorama'},
    'face-remix': {'face-remix'},
    'wasm': {'fat'}, 'browser': {'fat'},            # the page's emulator holds it
    'examples': set(),
}


def own(suite):
    name, _, folder = suite.partition(':')
    if name == 'builds':
        return None         # all of them
    if name == 'test':      # a crate's tests, on this computer; the games' are on drive's core
        parts = Path(folder).parts
        return LIBRARIES | {'drive'} | ({parts[1]} if parts[0] == 'rust-sdk' else set())
    return OWN[name]        # a suite that is not there has to be thought about first


def files(suite):
    """(path, line of `git ls-files -s`) of what counts"""
    lines = subprocess.run(['git', 'ls-files', '-s', '-z'], cwd=ROOT, capture_output=True, check=True, text=True).stdout.split('\0')
    listed = [(line.split('\t', 1)[1], line) for line in lines if line]
    packages = {path.split('/')[1] for path, _ in listed if re.fullmatch(r'rust-sdk/[^/]+/Cargo\.toml', path)}
    mine = own(suite)
    for path, line in listed:
        if NOTES.match(path):
            continue
        parts = path.split('/')
        if mine is not None and parts[0] == 'rust-sdk' and parts[1] in packages - mine and COMPILED.search(path) and not path.startswith(ALWAYS):
            continue
        yield path, line


def program(name):
    """the program's bytes and where its names are (`vpc symbol` is asked for some)"""
    if name == 'doom':
        return b''.join((ROOT / 'doom/image/build' / f).read_bytes() for f in ('doom.elf', 'doom1.wad'))
    found = list(ROOT.glob(f'rust-sdk/*/build/{name}.elf'))
    assert len(found) == 1, f'{name}: {len(found)} programs of this name are built'
    return found[0].read_bytes() + subprocess.run([ROOT / 'tools/vpc/target/release/vpc', 'symbols', name], capture_output=True, check=True).stdout


def machine():
    """what is not ours: GitHub's machine, whose image has the browser, and the compiler and tools for the computer"""
    try:
        import PIL
        pillow = PIL.__version__
    except ImportError:
        pillow = ''
    rustc = subprocess.run(['rustc', '-V'], cwd=ROOT, capture_output=True, text=True).stdout
    return f'{os.environ.get("ImageOS")} {os.environ.get("ImageVersion")} {sys.version} {pillow} {rustc}'


def key(suite, programs):
    h = hashlib.sha256(f'{suite}\n{machine()}\n'.encode())
    for _, line in files(suite):
        h.update(line.encode() + b'\n')
    for name in programs:
        h.update(f'{name} {hashlib.sha256(program(name)).hexdigest()}\n'.encode())
    return h.hexdigest()


def fetch():
    repository, name = os.environ['GITHUB_REPOSITORY'], os.environ['PASSED']
    before = OUT / 'passed-before'
    before.mkdir(parents=True, exist_ok=True)

    def api(path):
        return subprocess.run(['gh', 'api', f'repos/{repository}/actions/artifacts{path}'], capture_output=True, check=True, timeout=30).stdout

    def one(artifact):
        import io
        import zipfile
        with zipfile.ZipFile(io.BytesIO(api(f'/{artifact["id"]}/zip'))) as z:
            return [(Path(n).name, z.read(n)) for n in z.namelist()]
    # Only of runs of this repository's own branches
    listed = [a for a in json.loads(api(f'?name={name}&per_page={RUNS}'))['artifacts']
              if not a['expired'] and a['workflow_run']['head_repository_id'] == a['workflow_run']['repository_id']]
    with ThreadPoolExecutor(8) as pool:
        for found in pool.map(one, listed):
            for file, text in found:
                if re.fullmatch('[0-9a-f]{64}', file) and time.time() - json.loads(text)['when'] < DAYS * 86400:
                    (before / file).write_bytes(text)
    print(f'{len(list(before.iterdir()))} results of {len(listed)} runs')


if __name__ == '__main__':
    if sys.argv[1:] == ['fetch']:
        fetch()
    elif sys.argv[1:3] == ['key', '--files']:
        print('\n'.join(path for path, _ in files(sys.argv[3])))
    elif sys.argv[1:2] == ['key'] and len(sys.argv) > 2:
        print(key(sys.argv[2], sys.argv[3:]))
    else:
        sys.exit(__doc__)
