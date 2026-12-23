#!/usr/bin/env python3
"""Which check suites (tools/checks.sh) a change can affect, for .github/workflows/checks.yml.

    git diff --name-only origin/main...HEAD | python3 tools/choose_suites.py     from the changed paths
    python3 tools/choose_suites.py --suites "drive pd1000"                       these, by name ("" or "all": everything)

The choice and its reasons go to stderr; to stdout, what the workflow reads: any, printing (names for the C printing job, which runs
them in one go), suites and rust (JSON lists for the two matrices). A path not listed here means everything, never nothing.
"""
import json
import sys

C_PRINTING = ['preview', 'photo', 'print-short']
GROUPS = [['irq'], ['cpu', 'keys', 'demo'], ['session', 'wasm', 'browser']]      # suites that share a runner
RUST = ['devices', 'drive', 'pd1000']
ALL = ['preview', 'photo'] + sum(GROUPS, []) + RUST                       # print-short is part of photo

# the first rule that matches wins; a key ending in / is a folder
P = 'c-programs/photo-print/'
RULES = [
    # shared by other programs' images or checks
    *[('tools/sdk_writes.' + e, ALL) for e in ('txt', 'py')],               # what the SDK may write: every program's check
    *[(P + f, ALL) for f in ('printer_stock.', 'stock_loops.S', 'photo.', 'photo_tools.py', 'check_writes.py', 'check_disasm.py', 'check_head.py')],
    ('rust-sdk/pd1000/tools/gen_scene.py', ['devices', 'pd1000']),
    ('tools/parallel-runs.sh', ['photo', 'devices', 'pd1000']),
    # one program
    ('c-programs/preview/', ['preview']),
    (P, ['photo']),
    ('c-programs/irqtests/', ['irq']),
    ('c-programs/cputests/', ['cpu']),
    ('rust-sdk/keymeasure/', ['keys']),
    ('re/keys/ladder.py', ['keys']),
    ('rust-sdk/demo/', ['demo', 'wasm']),
    ('rust-sdk/example/', ['wasm', 'browser']),
    *[(f'rust-sdk/{name}/', [name]) for name in RUST],
    ('emu/', ['cpu', 'session', 'wasm', 'browser', 'print-short']),
    ('re/video/', []),                                                     # no suite plays videos
]


def suites_for(path):
    if path.endswith('.md') or path == 'LICENSE':
        return [], 'documentation'
    for key, suites in RULES:
        # keys ending in "." are file name stems (printer_stock.c and .h)
        if path == key or (key.endswith(('/', '.')) and path.startswith(key)):
            return suites, key
    return ALL, 'not a path with a narrower rule'


def main():
    args = sys.argv[1:]
    chosen = {}                                        # suite -> why
    if args[:1] == ['--suites']:
        names = ' '.join(args[1:]).replace(',', ' ').split()
        if not names or names == ['all']:
            names = ALL
        unknown = [n for n in names if n not in ALL + C_PRINTING]
        if unknown:
            sys.exit(f'no suite {" ".join(unknown)}; there are: {" ".join(ALL)} print-short')
        chosen = {n: 'asked for by name' for n in names}
    elif not args:
        paths = [line.strip() for line in sys.stdin if line.strip()]
        for path in paths:
            suites, why = suites_for(path)
            print(f'{path}: {" ".join(suites) if suites != ALL else "everything"} ({why})' if suites else f'{path}: nothing ({why})', file=sys.stderr)
            for s in suites:
                chosen.setdefault(s, path)
        if not paths:
            print('no changed path known: everything', file=sys.stderr)
            chosen = {n: 'no changed path known' for n in ALL}
    else:
        sys.exit(__doc__)
    if 'photo' in chosen:
        chosen.pop('print-short', None)
    print('chosen: ' + (', '.join(f'{s} (for {why})' for s, why in chosen.items()) or 'nothing'), file=sys.stderr)
    print(f'any={"true" if chosen else "false"}')
    print('printing=' + ' '.join(s for s in C_PRINTING if s in chosen))
    print('suites=' + json.dumps([' '.join(s for s in g if s in chosen) for g in GROUPS if any(s in chosen for s in g)]))
    print('rust=' + json.dumps([s for s in RUST if s in chosen]))


if __name__ == '__main__':
    main()
