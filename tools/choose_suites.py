#!/usr/bin/env python3
"""Which check suites (tools/checks.sh) a change can affect, for .github/workflows/checks.yml.

    git diff --name-only origin/main...HEAD | python3 tools/choose_suites.py     from the changed paths
    python3 tools/choose_suites.py --suites "drive pd1000"                       these, by name ("" or "all": everything)

The choice and its reasons go to stderr; to stdout, what the workflow reads: any, suites and rust (JSON lists for the two
matrices). A path not listed here means everything, never nothing.
"""
import json
import sys

GROUPS = [['irq'], ['cpu', 'demo', 'drive', 'pd1000'], ['session', 'wasm', 'browser']]      # suites that share a runner
RUST = ['devices']                     # the library's own suite, long: a runner to itself
ALL = sum(GROUPS, []) + RUST

# the first rule that matches wins; a key ending in / is a folder
RULES = [
    # shared by other programs' images or checks
    *[('tools/' + f, RUST) for f in ('sdk_writes.', 'spr_flow.py')],        # what the SDK may write: devices' checks
    ('rust-sdk/apx/tools/', RUST),
    *[(d, RUST + ['demo', 'drive', 'pd1000']) for d in ('rust-sdk/apx/', 'rust-sdk/apx-sys/')],
    ('rust-sdk/pd1000/tools/gen_scene.py', ['devices', 'pd1000']),
    ('tools/parallel-runs.sh', ['devices']),
    # one program
    ('c-programs/irqtests/', ['irq']),
    ('c-programs/cputests/', ['cpu']),
    *[(p, []) for p in ('rust-sdk/keymeasure/', 're/keys/')],              # the measurement is done: its check is run by hand
    ('rust-sdk/demo/', ['demo', 'wasm']),
    ('rust-sdk/example/', ['wasm', 'browser']),
    *[(f'rust-sdk/{name}/', [name]) for name in RUST + ['drive', 'pd1000']],
    ('emu/', ['cpu', 'session', 'wasm', 'browser', 'drive']),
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
        unknown = [n for n in names if n not in ALL]
        if unknown:
            sys.exit(f'no suite {" ".join(unknown)}; there are: {" ".join(ALL)}')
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
    print('chosen: ' + (', '.join(f'{s} (for {why})' for s, why in chosen.items()) or 'nothing'), file=sys.stderr)
    print(f'any={"true" if chosen else "false"}')
    print('suites=' + json.dumps([' '.join(s for s in g if s in chosen) for g in GROUPS if any(s in chosen for s in g)]))
    print('rust=' + json.dumps([s for s in RUST if s in chosen]))


if __name__ == '__main__':
    main()
