#!/usr/bin/env python3
"""What did the head receive? Reads the Rust emulator's head log (../emu-rs/target/release/vpcemu-rs with VPCEMU_HEAD=file: an INVENTED model of the
thermal head, see ../emu-rs/core/src/lab.rs), rebuilds every pass of every printed line, compares it with what the stock print loop 0x0204ab68 would send
for the pattern (gen_pattern.py), and draws the "printed" result. Host only.

    python3 check_head.py emu-out/RUN.head [--expect-lines N] [--png emu-out/RUN-printed.png]

Checks (each failure is listed under "problems"):
  * no anomaly line from the model (clock or latch while PA9 high, PA9 high while PB6 low, PB6 falling with PA9 high, PA9 high at the end);
  * every latch follows exactly 384 clock edges, with PA9 low and PB6 high;
  * every strobe pulse starts with PB6 high and sees no clock edge; 64 pulses per line, 32 per half-line, each after the latch of its pass;
  * the dots latched at each pulse are exactly the stock's: line t, half-line h, pass p heats dot k when k % 2 == h and pattern[k][t] <= 8p
    (stage n of the model's shift register = buffer row n, which is how the stock order puts it: dot 383 first, dot 0 last);
  * each pulse lasts (dots >> 3) + base units (base = 96 at band 0), at the emulator's measured length of one unit, and never more than
    PST_STROBE_UNITS_MAX = 120 units; the line's total within PST_LINE_UNITS_MAX = 7680;
  * the motor makes its half-steps at passes 0 and 16 of each half-line (4 per line), so line t is printed between half-steps 4t+1 and 4t+4.
Output: the reconstructed print as a PNG (one row per line, one column per dot, darkness = passes heated / 32, as gen_pattern.py draws the
intended one), and a comparison PNG (intended above, reconstructed below, mismatches in red).
"""
import sys
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import gen_pattern

UNITS_MAX, LINE_UNITS_MAX, DOTS, PASSES = 120, 7680, 384, 32

def parse(path):
    events = []
    for line in Path(path).read_text().split('\n'):
        f = line.split(' ', 2)
        if len(f) >= 2: events.append(f)
    return events

def main():
    args = sys.argv[1:]
    if not args: sys.exit(__doc__)
    path = Path(args[0])
    expect_lines = int(args[args.index('--expect-lines') + 1]) if '--expect-lines' in args else None
    out_png = Path(args[args.index('--png') + 1]) if '--png' in args else path.with_suffix('.printed.png')
    img = gen_pattern.pattern()
    problems, strobes, latches = [], [], []
    pb6, window, steps, last_m, phases = 0, -1, 0, None, 0
    windows = []
    for ev in parse(path):
        kind, t = ev[0], float(ev[1])
        rest = ev[2].split() if len(ev) > 2 else []
        if kind == 'X': problems.append('model: %s at %.6f' % (' '.join(rest), t))
        elif kind == 'P':
            pb6 = int(rest[0])
            if pb6: window += 1; steps = 0; last_m = None; windows.append({'on': t, 'strobes': 0, 'steps': 0, 'clocks_off': int(rest[1]) if len(rest) > 1 else 0})
            else: windows[-1]['off'] = t
        elif kind == 'M':
            state = int(rest[0])
            if state and (last_m is None or t - last_m > 20e-6): steps += 1; windows[-1]['steps'] = steps if windows else 0
            if state: last_m = t
        elif kind == 'L':
            clocks, pa9, pb6_l = int(rest[0]), int(rest[1]), int(rest[2])
            latches.append((t, clocks, window, steps))
            if clocks != DOTS: problems.append('latch at %.6f after %d clock edges (384 expected)' % (t, clocks))
            if pa9 or not pb6_l: problems.append('latch at %.6f with PA9 %d PB6 %d' % (t, pa9, pb6_l))
        elif kind == 'S':
            us, pb6_s, clocks, hexbits = float(rest[0]), int(rest[1]), int(rest[2]), rest[3]
            bits = bin(int(hexbits, 16))[2:].zfill(DOTS)            # stage 383 first
            dots = {DOTS - 1 - i for i, b in enumerate(bits) if b == '1'}
            strobes.append({'t': t, 'us': us, 'pb6': pb6_s, 'clocks': clocks, 'dots': dots, 'window': window, 'steps': steps})
            if not pb6_s: problems.append('pulse at %.6f with PB6 low' % t)
            if clocks: problems.append('pulse at %.6f saw %d clock edges' % (t, clocks))
            if windows: windows[-1]['strobes'] += 1
    # group the pulses per PB6 window: line = (half-steps so far in the window - 1) // 4, half-line from the half-step within the line
    by_window = {}
    for s in strobes:
        if s['steps'] < 1: problems.append('pulse at %.6f before the first half-step' % s['t']); continue
        line, quarter = (s['steps'] - 1) // 4, (s['steps'] - 1) % 4
        by_window.setdefault(s['window'], {}).setdefault(line, []).append((quarter, s))
    report = ['head log %s: %d pulses, %d latches, %d PB6 windows' % (path.name, len(strobes), len(latches), len(windows))]
    for n, wd in enumerate(windows):
        report.append('  window %d: PB6 %.6f +%.3f ms, %d half-steps, %d pulses; clock edges while PB6 was low before it: %d (the PD13 restore after a print, as stock 0x0202b5d4)' % (
            n, wd['on'], (wd.get('off', wd['on']) - wd['on']) * 1e3, wd['steps'], wd['strobes'], wd['clocks_off']))
    if expect_lines == 0 and strobes: problems.append('%d pulses in a run that must not print' % len(strobes))
    if expect_lines and not strobes: problems.append('no strobe pulse at all')
    first_picture = True
    unit_us_all = []
    for w, lines in sorted(by_window.items()):
        counts = [[0] * DOTS for _ in range(gen_pattern.LINES)]
        units_seen, per_line_units, compared, mismatched, lines_printed = [], [], 0, 0, 0
        for line, group in sorted(lines.items()):
            if line >= gen_pattern.LINES: problems.append('window %d: pulses for line %d (pattern has %d)' % (w, line, gen_pattern.LINES)); continue
            complete = len(group) == 2 * PASSES
            if not complete and line != max(lines): problems.append('window %d line %d: %d pulses (64 expected)' % (w, line, len(group)))
            if complete: lines_printed = line + 1
            for n, (quarter, s) in enumerate(group):
                half, p = n // PASSES, n % PASSES
                if quarter // 2 != half or (quarter % 2) != (p >= 16): problems.append('window %d line %d pulse %d after half-step %d of the line' % (w, line, n, quarter + 1))
                expected = {k for k in range(half, DOTS, 2) if img[k][line] <= 8 * p}
                compared += 1
                if s['dots'] != expected:
                    mismatched += 1
                    if mismatched <= 5: problems.append('window %d line %d half %d pass %d: %d dots latched, %d expected, %d differ' % (w, line, half, p, len(s['dots']), len(expected), len(s['dots'] ^ expected)))
                for k in s['dots']: counts[line][k] += 1
                units = (len(s['dots']) >> 3) + 96
                units_seen.append(units); unit_us_all.append((s['us'] / units, s))
            per_line_units.append(sum((len(s['dots']) >> 3) + 96 for q, s in group))
        partial = [l for l, g in lines.items() if len(g) != 2 * PASSES]
        if expect_lines is not None and lines_printed != expect_lines: problems.append('window %d: %d complete lines printed, %d expected' % (w, lines_printed, expect_lines))
        report.append('  window %d print: %d complete lines%s; %d passes compared with the stock rule, %d differ; max %d units per line (cap %d); %d units = %.1f ms at the camera\'s 1.667 us per unit' % (
            w, lines_printed, (' + %d pulses of line %d (stopped inside it)' % (len(lines[partial[0]]), partial[0])) if partial else '', compared, mismatched,
            max(per_line_units), LINE_UNITS_MAX, sum(units_seen), sum(units_seen) * 5 / 3 / 1e3))
        if max(per_line_units) > LINE_UNITS_MAX: problems.append('line total over the cap')
        done = lines_printed + (1 if partial else 0)
        wrong = sum(1 for t in range(lines_printed) for k in range(DOTS) if counts[t][k] != gen_pattern.passes(img[k][t]))
        if wrong: problems.append('window %d: %d dot-lines heated a different number of passes than intended' % (w, wrong))
        if first_picture:
            first_picture = False
            recon = [[255 - round(255 * min(counts[t][k], 32) / 32) if t < done else 235 for k in range(DOTS)] for t in range(gen_pattern.LINES)]
            gen_pattern.png(out_png, recon, 2)
            intended = [[255 - round(255 * gen_pattern.passes(img[k][t]) / 32) for k in range(DOTS)] for t in range(gen_pattern.LINES)]
            sep = [[(255, 255, 255)] * DOTS for _ in range(4)]
            diff = [[(255, 0, 0) if t < lines_printed and counts[t][k] != gen_pattern.passes(img[k][t]) else (recon[t][k],) * 3 for k in range(DOTS)] for t in range(gen_pattern.LINES)]
            gen_pattern.png(out_png.with_name(out_png.stem + '-compare.png'), [[(v,) * 3 for v in row] for row in intended] + sep + diff, 2)
            report.append('    reconstructed print: %s (%d of %d dot-lines of the complete lines differ from the intended passes; light gray = not printed); comparison (intended above): %s' % (
                out_png.name, wrong, lines_printed * DOTS, out_png.stem + '-compare.png'))
    if strobes:
        u = sorted(x for x, s in unit_us_all); med = u[len(u) // 2]
        longest = max(strobes, key=lambda s: s['us'])
        max_units = longest['us'] / med
        report.append('  pulses: %.3f..%.3f us emulated; one delay20 unit = %.4f us emulated (median of us / expected units, spread %.4f..%.4f); longest = %.1f units (cap %d)' % (
            min(s['us'] for s in strobes), longest['us'], med, u[0], u[-1], max_units, UNITS_MAX))
        if max_units > UNITS_MAX + 0.5: problems.append('a pulse of %.1f units, over the cap of %d' % (max_units, UNITS_MAX))
        if u[-1] / u[0] > 1.05: problems.append('pulse lengths are not (dots >> 3) + 96 units: ratio spread %.3f' % (u[-1] / u[0]))
    report.append('problems: ' + ('none' if not problems else ''))
    report += ['  ' + p for p in problems[:40]]
    print('\n'.join(report))
    return 1 if problems else 0

if __name__ == '__main__':
    sys.exit(main())
