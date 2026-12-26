#!/usr/bin/env python3
"""What did the head receive? Reads the emulator's head log (../../emu vpcemu with VPCEMU_HEAD=file / --head-log: an INVENTED model of
the thermal head, see ../../emu/core/src/lab.rs), rebuilds every pass of every printed line, compares it with what the stock print loop 0x0204ab68 would send
for the print buffer the image held (dumped from the emulator's memory at the end of the run), and draws the "printed" result. Host only.
printer4's check, with the buffer read from a file instead of gen_pattern.py.

    python3 check_head.py emu-out/RUN.head --buffer emu-out/RUN-buffer.raw [--lines 512] [--expect-lines N | --least-lines N] [--png emu-out/RUN-printed.png]

Checks (each failure is listed under "problems"):
  * no anomaly line from the model (clock or latch while PA9 high, PA9 high while PB6 low, PB6 falling with PA9 high, PA9 high at the end);
  * every latch follows exactly 384 clock edges, with PA9 low and PB6 high;
  * every strobe pulse starts with PB6 high and sees no clock edge; 64 pulses per line, 32 per half-line, each after the latch of its pass;
  * the dots latched at each pulse are exactly the stock's: line t, half-line h, pass p heats dot k when k % 2 == h and pattern[k][t] <= 8p
    (stage n of the model's shift register = buffer row n, which is how the stock order puts it: dot 383 first, dot 0 last);
  * each pulse lasts (dots >> 3) + base units (base = 96 at band 0), at the emulator's measured length of one unit, and never more than
    PST_STROBE_UNITS_MAX = 120 units; the line's total within PST_LINE_UNITS_MAX = 7680;
  * the motor makes its half-steps at passes 0 and 16 of each half-line (4 per line), so line t is printed between half-steps 4t+1 and 4t+4.
Output (darkness = passes heated / 32; light grey = not printed):
  RUN-printed.png        the photo as it comes out, turned upright: row k = dot k (dot 0 at the top), column t = line t (first line at the left);
  RUN-printed-strip.png  the paper strip held as the HELLO of printer4 was read (first printed line at the top, dot 383 at the left): the
                         same picture turned a quarter turn clockwise (NOTES.md, orientation);
  RUN-printed-compare.png  intended passes (from the buffer) above, reconstructed below, mismatches in red, in the RUN-printed.png orientation.
"""
import sys
from pathlib import Path
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import photo_tools

class Buffer:
    """the print buffer as the stock loop reads it: img[k][t] = byte of dot k, line t"""
    def __init__(self, path, lines):
        data = Path(path).read_bytes()
        assert len(data) == 384 * lines, 'buffer file is not 384 x %d bytes' % lines
        self.LINES = lines
        self.img = [data[k * lines:(k + 1) * lines] for k in range(384)]
    @staticmethod
    def passes(v): return photo_tools.passes(v)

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
    least = int(args[args.index('--least-lines') + 1]) if '--least-lines' in args else 0       # a print stopped early
    out_png = Path(args[args.index('--png') + 1]) if '--png' in args else path.with_suffix('.printed.png')
    lines_total = int(args[args.index('--lines') + 1]) if '--lines' in args else 512
    gen_pattern = Buffer(args[args.index('--buffer') + 1], lines_total)
    img = gen_pattern.img
    # an image with apx's print-modes: the cap, the units before the dots' share, and the dots mode, whose pulses have no such share
    global UNITS_MAX, LINE_UNITS_MAX
    base = int(args[args.index('--base') + 1]) if '--base' in args else 96
    if '--cap' in args: UNITS_MAX = int(args[args.index('--cap') + 1]); LINE_UNITS_MAX = 64 * UNITS_MAX
    share = (lambda dots: 0) if '--dots' in args else (lambda dots: len(dots) >> 3)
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
    if (expect_lines or least) and not strobes: problems.append('no strobe pulse at all')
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
                units = share(s['dots']) + base
                units_seen.append(units); unit_us_all.append((s['us'] / units, s))
            per_line_units.append(sum(share(s['dots']) + base for q, s in group))
        partial = [l for l, g in lines.items() if len(g) != 2 * PASSES]
        if expect_lines is not None and lines_printed != expect_lines: problems.append('window %d: %d complete lines printed, %d expected' % (w, lines_printed, expect_lines))
        if lines_printed < least: problems.append('window %d: %d complete lines printed, at least %d expected' % (w, lines_printed, least))
        report.append('  window %d print: %d complete lines%s; %d passes compared with the stock rule, %d differ; max %d units per line (cap %d); %d units = %.1f ms at the camera\'s 1.667 us per unit' % (
            w, lines_printed, (' + %d pulses of line %d (stopped inside it)' % (len(lines[partial[0]]), partial[0])) if partial else '', compared, mismatched,
            max(per_line_units), LINE_UNITS_MAX, sum(units_seen), sum(units_seen) * 5 / 3 / 1e3))
        if max(per_line_units) > LINE_UNITS_MAX: problems.append('line total over the cap')
        done = lines_printed + (1 if partial else 0)
        wrong = sum(1 for t in range(lines_printed) for k in range(DOTS) if counts[t][k] != gen_pattern.passes(img[k][t]))
        if wrong: problems.append('window %d: %d dot-lines heated a different number of passes than intended' % (w, wrong))
        if first_picture:
            first_picture = False
            L = gen_pattern.LINES
            dark = lambda n: 255 - round(255 * min(n, 32) / 32)
            recon = [[dark(counts[t][k]) if t < done else 200 for t in range(L)] for k in range(DOTS)]          # row k = dot k, column t = line t
            photo_tools.png(out_png, recon)
            strip = [[recon[k][t] for k in range(DOTS - 1, -1, -1)] for t in range(L)]                          # row t = line t, dot 383 at the left
            photo_tools.png(out_png.with_name(out_png.stem + '-strip.png'), strip)
            intended = [[dark(gen_pattern.passes(img[k][t])) for t in range(L)] for k in range(DOTS)]
            sep = [[(255, 255, 255)] * L for _ in range(4)]
            diff = [[(255, 0, 0) if t < lines_printed and counts[t][k] != gen_pattern.passes(img[k][t]) else (recon[k][t],) * 3 for t in range(L)] for k in range(DOTS)]
            photo_tools.png(out_png.with_name(out_png.stem + '-compare.png'), [[(v,) * 3 for v in row] for row in intended] + sep + diff)
            report.append('    reconstructed print: %s, as the strip: %s (%d of %d dot-lines of the complete lines differ from the intended passes; light grey = not printed); comparison (intended above): %s' % (
                out_png.name, out_png.stem + '-strip.png', wrong, lines_printed * DOTS, out_png.stem + '-compare.png'))
    if strobes:
        u = sorted(x for x, s in unit_us_all); med = u[len(u) // 2]
        longest = max(strobes, key=lambda s: s['us'])
        max_units = longest['us'] / med
        report.append('  pulses: %.3f..%.3f us emulated; one delay20 unit = %.4f us emulated (median of us / expected units, spread %.4f..%.4f); longest = %.1f units (cap %d)' % (
            min(s['us'] for s in strobes), longest['us'], med, u[0], u[-1], max_units, UNITS_MAX))
        if max_units > UNITS_MAX + 0.5: problems.append('a pulse of %.1f units, over the cap of %d' % (max_units, UNITS_MAX))
        if u[-1] / u[0] > 1.05: problems.append('pulse lengths are not as the units expected: ratio spread %.3f' % (u[-1] / u[0]))
    report.append('problems: ' + ('none' if not problems else ''))
    report += ['  ' + p for p in problems[:40]]
    print('\n'.join(report))
    return 1 if problems else 0

if __name__ == '__main__':
    sys.exit(main())
