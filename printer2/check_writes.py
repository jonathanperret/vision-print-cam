#!/usr/bin/env python3
"""Which registers does the printer2 image write? From the write trace of the Rust emulator (../emu-rs/target/release/vpcemu-rs with VPCEMU_WTRACE). Host only.

    VPCEMU_WTRACE=/dev/stdout ../emu-rs/target/release/vpcemu-rs doom ... | python3 check_writes.py aggregate out.json window|refuse|abort
    python3 check_writes.py report --image emu-out/printer2-*.json --doom emu-out/doom-*.json
    python3 check_writes.py list emu-out/printer2-*.json          every write site with its PC

A trace line is: time, PC, register, stored value before, value written. `aggregate` keeps, per register and per PC, the number of
writes, the bits that changed, the bits that went 0 -> 1 and 1 -> 0, and per register the value before the first write and the last
value written. `report` names the function of every PC with addr2line and checks:

  * writes made by this folder's printer_stock.c: only the registers and bits listed in PRINTER below, and in the direction given
    there (PA9's bit only ever falls, except in 0x8380 where it only rises; PB6 only in 0x8004);
  * PB6 (head supply): changed only by printer_stock.c, only in 0x8004, high for at most the window cap each time, low at the end of
    every run; never written in the runs that must refuse or abort;
  * PA9, whoever writes: its bit never rises in the level (0x8000), pull-up (0x8080) or force-high (0x81c0) register, in any run;
  * the pins that must not move (PA3; PB0 PB1 PB5; PD0 PD13 PD15; PE10 PE11 PE15): no bit changed in any pin register, by anyone;
    PA6 (thermistor): changed by printer_stock.c only, never in the level register; PA7 (paper / UART TX): changed by printer_stock.c
    and the SDK's UART only, never in the level register by printer_stock.c;
  * writes made by any other code of the image (the SDK): only registers the DOOM image also writes, and in the pin and clock
    registers only bits the DOOM image also changes;
  * no write at all from main.c, stubs.c or stock_loops.S;
  * end of run against start of run, every pin register: only PA9 (this experiment), PA7 (the SDK's UART) and the screen's pins (PC5..PC12, PE1..PE4) differ.

    VPCEMU_WTRACE=/dev/stdout ../emu-rs/target/release/vpcemu-rs doom ... | python3 check_writes.py aggregate out.json [expect]
expect = "window" (PB6 must rise), "refuse" (PB6 must not be written, bank A config writes allowed) or "abort" (no write at all from
printer_stock.c).

Bits that never change in any run cannot be seen, so the runs start from different register contents (all pin registers 0, all 1,
and a stock-like state); a masked read-modify-write shows its mask in at least one of them.
"""
import json, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
TOOLCHAIN = ROOT / 'appotech-sdk' / 'toolchain' / 'install' / 'bin'
IMAGE_ELF = HERE / 'build' / 'printer2.elf'
DOOM_ELF = ROOT / 'Action_Digital_Kids_Camera_DOOM' / 'firmware' / 'build' / 'vision-211646' / 'doom.elf'
EXPERIMENT_FILE = 'printer_stock.c'
SILENT_FILES = ('main.c', 'stubs.c', 'stock_loops.S')

PA9, PA7, PA6, PB6 = 0x200, 0x080, 0x040, 0x040
CAP_SECONDS = 0.100        # PST_WINDOW_CAP_MS in printer_stock.h
# What printer_stock.c may write: register -> (bits that may rise, bits that may fall, what). Stock addresses in NOTES.md.
PRINTER = {
    0x8000: (0, PA9, 'bank A level: PA9 low (stock 0x02049a30, 0x0204ab30)'),
    0x8004: (PB6, PB6, 'bank B level: PB6 supply on (stock 0x0204aef4) and off (0x0204a4d0, 0x0204b008)'),
    0x8040: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A direction: PA9 output, PA6 PA7 input (0x02049a64, 0x0204aee0) and back'),
    0x8080: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A pull-up: PA9 PA7 off, PA6 on, and back'),
    0x80c0: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A pull-down: off, and back'),
    0x8100: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A 0x8100 (function): cleared, and back'),
    0x8140: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A 0x8140: cleared, and back'),
    0x81c0: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A force-high: off, and back'),
    0x8200: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A force-low: off, and back'),
    0x8380: (PA9 | PA6 | PA7, PA6 | PA7, 'bank A 0x8380: PA9 PA6 PA7 set, PA6 PA7 back'),
}
BITWISE = lambda reg: 0x8000 <= reg <= 0x83ff or 0x8840 <= reg <= 0x8868      # pins, mux, clock gates, dividers, analog control
FORBIDDEN = {  # pins nobody may change: bank -> bits
    0: 0x0008,   # PA3 motor
    1: 0x0023,   # PB0 lamp, PB1, PB5 latch (PB6: its own rule)
    3: 0xa001,   # PD0 motor, PD13 clock, PD15 data
    4: 0x8c00,   # PE10, PE11 motor, PE15
}
END_MAY_DIFFER = {0: PA9 | 0x80, 2: 0x1fe0, 4: 0x001e}     # end of run against start: PA9, PA7 (UART), PC5..PC12 and PE1..PE4 (screen)


def aggregate(out, expect):
    regs = defaultdict(lambda: defaultdict(lambda: [0, 0, 0, 0, 0]))  # reg -> pc -> [count, changed, or of values, rose, fell]
    first, last, lines, pb6 = {}, {}, 0, []
    for line in sys.stdin:
        parts = line.split()
        if len(parts) != 5: continue
        pc, reg, old, new = (int(x, 16) for x in parts[1:])
        if reg == 0x8004 and (old ^ new) & PB6: pb6.append((float(parts[0]), (new >> 6) & 1, pc))
        e = regs[reg][pc]
        e[0] += 1; e[1] |= old ^ new; e[2] |= new; e[3] |= ~old & new; e[4] |= old & ~new
        first.setdefault(reg, old); last[reg] = new
        lines += 1
    Path(out).write_text(json.dumps({'writes': {'%04x' % r: {'%08x' % pc: v for pc, v in pcs.items()} for r, pcs in sorted(regs.items())},
                                     'first': {'%04x' % r: v for r, v in first.items()}, 'last': {'%04x' % r: v for r, v in last.items()},
                                     'pb6': pb6, 'expect': expect}))
    print(f'{out}: {lines} writes to {len(regs)} registers', file=sys.stderr)


def load(paths):
    merged = defaultdict(lambda: defaultdict(lambda: [0, 0, 0, 0, 0]))
    for path in paths:
        for reg, pcs in json.loads(Path(path).read_text())['writes'].items():
            for pc, values in pcs.items():
                e = merged[int(reg, 16)][int(pc, 16)]
                e[0] += values[0]
                for i in range(1, 5): e[i] |= values[i]
    return merged


def where(elf, pcs):
    """pc -> (function, source file name) of the outermost (not inlined) function containing it"""
    pcs = sorted(pcs)
    if not pcs: return {}
    out = subprocess.run([str(TOOLCHAIN / 'or1k-appotech-elf-addr2line'), '-a', '-i', '-f', '-e', str(elf)] + ['%x' % p for p in pcs],
                         capture_output=True, text=True, check=True).stdout.split('\n')
    result, current, frames = {}, None, []
    def close():
        if current is not None: result[current] = (frames[-2], Path(frames[-1].split(':')[0]).name)
    for line in out:
        if line.startswith('0x'):
            close(); current, frames = int(line, 16), []
        elif line: frames.append(line)
    close()
    return result


def is_pin_register(reg):
    """0x8000..0x833c and 0x8380..0x83fc are per-bank pin registers (register + 4 * bank); 0x8340..0x837c are the pin mux."""
    return 0x8000 <= reg <= 0x83ff and not 0x8340 <= reg <= 0x837f
def bank(reg): return (reg >> 2) & 15


def report(image_paths, doom_paths):
    image, doom = load(image_paths), load(doom_paths)
    names = where(IMAGE_ELF, {pc for pcs in image.values() for pc in pcs})
    doom_changed = {reg: 0 for reg in doom}
    for reg, pcs in doom.items():
        for values in pcs.values(): doom_changed[reg] |= values[1]
    problems = []
    print('register  writes  rose      fell      by (function, file)                                verdict')
    for reg in sorted(image):
        by_file = defaultdict(lambda: [0, 0, 0, set()])
        for pc, (count, changed, written, rose, fell) in image[reg].items():
            function, file = names[pc]
            e = by_file[file]; e[0] += count; e[1] |= rose; e[2] |= fell; e[3].add(function)
        for file, (count, rose, fell, functions) in sorted(by_file.items()):
            changed = rose | fell
            bad = True
            if file == EXPERIMENT_FILE:
                allowed = PRINTER.get(reg)
                if allowed is None: verdict = 'NOT A REGISTER OF THE EXPERIMENT'
                elif rose & ~allowed[0]: verdict = 'BITS %08x ROSE (allowed %08x)' % (rose & ~allowed[0], allowed[0])
                elif fell & ~allowed[1]: verdict = 'BITS %08x FELL (allowed %08x)' % (fell & ~allowed[1], allowed[1])
                else: verdict, bad = 'experiment: ' + allowed[2], False
            elif file in SILENT_FILES:
                verdict = 'WRITE FROM ' + file
            elif reg not in doom:
                verdict = 'NOT WRITTEN BY THE DOOM IMAGE'
            elif BITWISE(reg) and changed & ~doom_changed[reg]:
                verdict = 'BITS %08x NOT CHANGED BY THE DOOM IMAGE' % (changed & ~doom_changed[reg])
            else:
                verdict, bad = 'as the DOOM image' + (' (changes %08x there)' % doom_changed[reg] if BITWISE(reg) else ''), False
            if bad: problems.append((reg, file, verdict))
            print('%04x  %8d  %08x  %08x  %-50s %s' % (reg, count, rose, fell, (', '.join(sorted(functions)) + ' (' + file + ')')[:50], verdict))

    print('\nPA9 (strobe), any writer, all runs: bit 9 of the level, pull-up and force-high registers of bank A')
    for reg, label in ((0x8000, 'level'), (0x8080, 'pull-up'), (0x81c0, 'force-high')):
        rose = fell = 0
        for count, changed, written, r, f in image.get(reg, {}).values(): rose |= r; fell |= f
        print('  %04x %-10s rose: %s   fell: %s' % (reg, label, 'YES' if rose & PA9 else 'never', 'yes' if fell & PA9 else 'never'))
        if rose & PA9: problems.append((reg, '-', 'PA9 BIT ROSE'))

    print('\nPA6 (thermistor) and PA7 (paper sensor / UART TX): writers of bits 6 and 7 in bank A pin registers')
    for reg in sorted(image):
        if not is_pin_register(reg) or bank(reg) != 0: continue
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            bits = (rose | fell) & (PA6 | PA7)
            if not bits: continue
            function, file = names[pc]
            print('  %04x %08x bits %03x %s (%s)' % (reg, pc, bits, function, file))
            if bits & PA6 and (file != EXPERIMENT_FILE or reg == 0x8000): problems.append((reg, file, 'PA6 CHANGED OUTSIDE THE THERMISTOR READ'))
            if bits & PA7 and not (file == 'uart.c' or (file == EXPERIMENT_FILE and reg != 0x8000)): problems.append((reg, file, 'PA7 CHANGED BY ' + file))

    print('\nPB6 (head supply): writers of bit 6 in bank B pin registers, all runs')
    for reg in sorted(image):
        if not is_pin_register(reg) or bank(reg) != 1: continue
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            if not changed & PB6: continue
            function, file = names[pc]
            print('  %04x %08x %s (%s) rose %s fell %s' % (reg, pc, function, file, 'yes' if rose & PB6 else 'no', 'yes' if fell & PB6 else 'no'))
            if reg != 0x8004 or file != EXPERIMENT_FILE: problems.append((reg, file, 'PB6 CHANGED OUTSIDE pb6_high/pb6_low'))
    print('  windows per run (time PB6 rose -> fell, emulated seconds):')
    for path in image_paths:
        data = json.loads(Path(path).read_text())
        events, expect, name = data.get('pb6', []), data.get('expect'), Path(path).stem
        windows, opened = [], None
        for t, level, pc in events:
            if level and opened is None: opened = t
            elif not level and opened is not None: windows.append((opened, t)); opened = None
            else: problems.append((0x8004, name, 'PB6 EVENT OUT OF ORDER at %.6f' % t))
        if opened is not None: problems.append((0x8004, name, 'PB6 STILL HIGH AT THE END OF THE RUN'))
        print('    %-26s expect %-7s %s' % (name, expect, ', '.join('%.6f +%.3f ms' % (a, (b - a) * 1e3) for a, b in windows) or 'PB6 never raised'))
        for a, b in windows:
            if b - a > CAP_SECONDS: problems.append((0x8004, name, 'WINDOW %.3f ms LONGER THAN THE CAP' % ((b - a) * 1e3)))
        if expect == 'window' and not windows: problems.append((0x8004, name, 'EXPECTED A SUPPLY WINDOW, NONE'))
        if expect in ('refuse', 'abort') and events: problems.append((0x8004, name, 'PB6 WRITTEN IN A RUN THAT MUST NOT RAISE IT'))
        if expect == 'abort':
            mine = load([path]); here = where(IMAGE_ELF, {pc for pcs in mine.values() for pc in pcs})
            n = sum(1 for reg, pcs in mine.items() for pc in pcs if here[pc][1] == EXPERIMENT_FILE)
            print('      abort run: %d write sites from %s' % (n, EXPERIMENT_FILE))
            if n: problems.append((0, name, 'WRITES FROM %s IN THE ABORT RUN' % EXPERIMENT_FILE))

    print('\nbits changed on the pins that must not move (PA3; PB0 PB1 PB5; PD0 PD13 PD15; PE10 PE11 PE15), any pin register, any writer:')
    any_forbidden = False
    for reg in sorted(image):
        if not is_pin_register(reg): continue
        bits = FORBIDDEN.get(bank(reg), 0)
        changed = 0
        for values in image[reg].values(): changed |= values[1]
        if changed & bits:
            any_forbidden = True
            problems.append((reg, '-', 'FORBIDDEN PIN BITS %04x CHANGED' % (changed & bits)))
            print('  %04x: bits %04x changed' % (reg, changed & bits))
    if not any_forbidden: print('  none')

    print('\nend of run against start of run, pin registers (value before the first write, last value written):')
    for path in image_paths:
        data = json.loads(Path(path).read_text())
        lines, strobe = [], None
        for reg, before in sorted(data['first'].items()):
            r = int(reg, 16)
            if not is_pin_register(r): continue
            after = data['last'][reg]
            if r == 0x8000: strobe = (before >> 9 & 1, after >> 9 & 1)
            extra = (before ^ after) & ~END_MAY_DIFFER.get(bank(r), 0)
            if before != after: lines.append('%s %04x>%04x%s' % (reg, before, after, ' UNEXPLAINED %04x' % extra if extra else ''))
            if extra: problems.append((r, Path(path).name, 'END STATE DIFFERS FROM START: %04x' % extra))
        if json.loads(Path(path).read_text()).get('expect') == 'abort':      # nothing on the printer side may have been written, PA9 included
            if strobe is not None and strobe[0] != strobe[1]: problems.append((0x8000, Path(path).name, 'PA9 CHANGED IN THE ABORT RUN'))
        elif strobe is None or strobe[1]: problems.append((0x8000, Path(path).name, 'PA9 DOES NOT END LOW'))
        print('  %-28s PA9 level %s; differ: %s' % (Path(path).stem, 'not written' if strobe is None else '%d>%d' % strobe, ', '.join(lines) or 'nothing'))

    print('\n%d register(s) written; problems: %s' % (len(image), 'none' if not problems else ''))
    for reg, file, verdict in problems: print('  %04x (%s): %s' % (reg, file, verdict))
    return 1 if problems else 0


def listing(paths):
    """every write site: register, PC, number of writes, bits that rose and fell, OR of the values written, function, file"""
    image = load(paths)
    names = where(IMAGE_ELF, {pc for pcs in image.values() for pc in pcs})
    print('register  pc        writes    rose      fell      values-or  function (file)')
    for reg in sorted(image):
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            print('%04x      %08x %8d  %08x  %08x  %08x   %s (%s)' % (reg, pc, count, rose, fell, written, names[pc][0], names[pc][1]))


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == 'aggregate':
        aggregate(sys.argv[2], sys.argv[3])
    elif len(sys.argv) > 2 and sys.argv[1] == 'list':
        listing(sys.argv[2:])
    elif len(sys.argv) > 4 and sys.argv[1] == 'report' and sys.argv[2] == '--image' and '--doom' in sys.argv:
        split = sys.argv.index('--doom')
        sys.exit(report(sys.argv[3:split], sys.argv[split + 1:]))
    else:
        sys.exit(__doc__)
