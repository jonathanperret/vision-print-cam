#!/usr/bin/env python3
"""The key ladder: which wiring fits the single readings, and what two or three keys together would read.

    python3 re/keys/ladder.py            the fits and the tables quoted in README.md
Everything about two keys is a PREDICTION: only single keys have been read on the camera.
"""
from itertools import combinations

FULL = 1023
E12 = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2]
E24 = sorted(E12 + [1.1, 1.3, 1.6, 2.0, 2.4, 3.0, 3.6, 4.3, 5.1, 6.2, 7.5, 9.1])
# running image, owner pressing (AGENTS.md); the sister camera: owner of the Silvergear (its docs/HARDWARE.md)
THIS = {'POWER': 6, 'UP': 131, 'SHUTTER': 240, 'BACK': 514, 'M': 705, 'PRINT': 788, 'DOWN': 916}
SILVERGEAR = {'PRINT': 134, 'EXIT': 413, 'SHUTTER': 512, 'MODE': 614}
CENTRES = {'POWER': 15, 'UP': 132, 'SHUTTER': 255, 'BACK': 514, 'M': 712, 'PRINT': 791, 'DOWN': 921}


def ohms(v, pull=10.0):
    return pull * v / (FULL - v)


def reads(r, pull=10.0):
    return FULL * r / (r + pull)


def nearest(r, series):
    return min((abs(m * 10 ** d / r - 1), m * 10 ** d) for m in series for d in range(-3, 4))[1]


def fit(values, wiring, series):
    """Standard values nearest to each resistor, for the pull-up that fits best around 10 k; worst and rms error in counts."""
    best = None
    vs = sorted(values)
    for p in range(960, 1041):
        pull, total, parts, errors = p / 100, 0.0, [], []
        for v in vs:
            want = ohms(v, pull)
            if wiring == 'own':
                part = r = nearest(want, series)
            else:
                part = nearest(max(want - total, 1e-3), series)
                r = total = total + part
            parts.append(part)
            errors.append(reads(r, pull) - v)
        rms = (sum(e * e for e in errors) / len(errors)) ** .5
        if best is None or rms < best[0]:
            best = (rms, max(map(abs, errors)), pull, parts)
    return best


def together(keys, values, wiring='own'):
    """Own resistor per key: conductances add. Chain (keys tap one string of resistors): the lowest key hides the others."""
    if wiring == 'chain':
        return min(values[k] for k in keys)
    g = sum(FULL / values[k] - 1 for k in keys)
    return FULL / (1 + g)


def main():
    print('Fits with standard resistors (pull-up free between 9.6 and 10.4 k):')
    for name, values in (('this camera, measured, without POWER', [v for k, v in THIS.items() if k != 'POWER']),
                         ('Silvergear, measured', list(SILVERGEAR.values()))):
        for series, s in (('E12', E12), ('E24', E24)):
            for wiring in ('own', 'chain'):
                if wiring == 'chain' and name[0] == 'S':
                    continue            # its other keys were not measured: the chain has unknown links
                rms, worst, pull, parts = fit(values, wiring, s)
                print(f'  {name:38} {series} {wiring:5}: rms {rms:4.1f}, worst {worst:4.1f} counts, pull-up {pull:.2f}k, ' + ' '.join(f'{p:g}' for p in parts))
    keys = [k for k in THIS if k != 'POWER']
    print('\nPairs, own resistors (sorted), with the gap to the nearest other state of one or two keys:')
    states = {(k,): THIS[k] for k in keys}
    states.update({p: together(p, THIS) for p in combinations(keys, 2)})
    order = sorted(states.items(), key=lambda kv: kv[1])
    for i, (s, v) in enumerate(order):
        gap = min(abs(v - w) for t, w in order if t != s)
        near = min((abs(v - w), t) for t, w in order if t != s)[1]
        print(f'  {v:6.1f}  {"+".join(s):16} gap {gap:5.1f} to {"+".join(near)}')
    print('\nPOWER with any key:', ', '.join(f'{k} {together(("POWER", k), THIS):.1f}' for k in keys))
    print('\nTriples with the fewest confusions, own resistors:')
    rows = []
    for t in combinations(keys, 3):
        v = together(t, THIS)
        subs = [together(c, THIS) for n in (1, 2) for c in combinations(t, n)]
        rows.append((min(abs(v - w) for w in subs), v, t))
    for g, v, t in sorted(rows, reverse=True)[:8]:
        print(f'  {v:6.1f}  {"+".join(t):20} {g:5.1f} from the nearest subset')


if __name__ == '__main__':
    main()
