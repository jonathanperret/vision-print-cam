#!/usr/bin/env python3
"""Which registers does the printer1 image write? From the write trace of the Rust emulator (../emu-rs/target/release/vpcemu-rs with VPCEMU_WTRACE). Host only.

    VPCEMU_WTRACE=/dev/stdout ../emu-rs/target/release/vpcemu-rs doom ... | python3 check_writes.py aggregate out.json
    python3 check_writes.py report --image emu-out/printer1-*.json --doom emu-out/doom-*.json
    python3 check_writes.py list emu-out/printer1-*.json          every write site with its PC

A trace line is: time, PC, register, stored value before, value written. `aggregate` keeps, per register and per PC, the number of
writes, the bits that changed, the bits that went 0 -> 1 and 1 -> 0, and per register the value before the first write and the last
value written. `report` names the function of every PC with addr2line and checks:

  * writes made by this folder's printer_stock.c: only the registers and bits listed in PRINTER below, and in the direction given
    there (PA9's bit only ever falls, except in 0x8380 where it only rises);
  * PA9, whoever writes: its bit never rises in the level (0x8000), pull-up (0x8080) or force-high (0x81c0) register, in any run;
  * the pins that must not move (PA3; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15): no bit changed in any pin register, by anyone;
    PA6 (thermistor): changed by printer_stock.c only, never in the level register, and back at its start value at the end of the run;
  * writes made by any other code of the image (the SDK): only registers the DOOM image also writes, and in the pin and clock
    registers only bits the DOOM image also changes;
  * no write at all from main.c, stubs.c or stock_loops.S;
  * end of run against start of run, every pin register: only PA9 (this experiment), PA7 (the SDK's UART) and the screen's pins (PC5..PC12, PE1..PE4) differ.

Bits that never change in any run cannot be seen, so the runs start from different register contents (all pin registers 0, all 1,
and a stock-like state); a masked read-modify-write shows its mask in at least one of them.
"""
import json, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
TOOLCHAIN = ROOT / 'appotech-sdk' / 'toolchain' / 'install' / 'bin'
IMAGE_ELF = HERE / 'build' / 'printer1.elf'
DOOM_ELF = ROOT / 'Action_Digital_Kids_Camera_DOOM' / 'firmware' / 'build' / 'vision-211646' / 'doom.elf'
EXPERIMENT_FILE = 'printer_stock.c'
SILENT_FILES = ('main.c', 'stubs.c', 'stock_loops.S')

PA9, PA6 = 0x200, 0x040
# What printer_stock.c may write: register -> (bits that may rise, bits that may fall, what). Stock addresses in NOTES.md.
PRINTER = {
    0x8000: (0, PA9, 'bank A level: PA9 low (stock 0x02049a30, 0x0204ab30)'),
    0x8040: (PA6, PA9 | PA6, 'bank A direction: PA9 output (0x0204ab20), PA6 input (0x02049a64) and back'),
    0x8080: (PA6, PA9 | PA6, 'bank A pull-up: PA9 off, PA6 on and back'),
    0x80c0: (PA6, PA9 | PA6, 'bank A pull-down: PA9 off, PA6 off and back'),
    0x8100: (PA6, PA9 | PA6, 'bank A 0x8100: PA9 and PA6 cleared, PA6 back'),
    0x8140: (PA6, PA9 | PA6, 'bank A 0x8140: PA9 and PA6 cleared, PA6 back'),
    0x81c0: (PA6, PA9 | PA6, 'bank A force-high: PA9 and PA6 off, PA6 back'),
    0x8200: (PA6, PA9 | PA6, 'bank A force-low: PA9 and PA6 off, PA6 back'),
    0x8380: (PA9 | PA6, PA6, 'bank A 0x8380: PA9 and PA6 set, PA6 back'),
    0x9830: (0xffffffff, 0xffffffff, 'timer 3 control (stock 0x02029158)'),
    0x9834: (0xffffffff, 0xffffffff, 'timer 3 count (stock 0x02029164)'),
    0x9838: (0xffffffff, 0xffffffff, 'timer 3 reload (stock 0x02029160)'),
}
BITWISE = lambda reg: 0x8000 <= reg <= 0x83ff or 0x8840 <= reg <= 0x8868      # pins, mux, clock gates, dividers, analog control
FORBIDDEN = {  # pins nobody may change: bank -> bits
    0: 0x0008,   # PA3 motor
    1: 0x0063,   # PB0 lamp, PB1, PB5 latch, PB6 head supply
    3: 0xa001,   # PD0 motor, PD13 clock, PD15 data
    4: 0x8c00,   # PE10, PE11 motor, PE15
}
END_MAY_DIFFER = {0: PA9 | 0x80, 2: 0x1fe0, 4: 0x001e}     # end of run against start: PA9, PA7 (UART), PC5..PC12 and PE1..PE4 (screen)


def aggregate(out):
    regs = defaultdict(lambda: defaultdict(lambda: [0, 0, 0, 0, 0]))  # reg -> pc -> [count, changed, or of values, rose, fell]
    first, last, lines = {}, {}, 0
    for line in sys.stdin:
        parts = line.split()
        if len(parts) != 5: continue
        pc, reg, old, new = (int(x, 16) for x in parts[1:])
        e = regs[reg][pc]
        e[0] += 1; e[1] |= old ^ new; e[2] |= new; e[3] |= ~old & new; e[4] |= old & ~new
        first.setdefault(reg, old); last[reg] = new
        lines += 1
    Path(out).write_text(json.dumps({'writes': {'%04x' % r: {'%08x' % pc: v for pc, v in pcs.items()} for r, pcs in sorted(regs.items())},
                                     'first': {'%04x' % r: v for r, v in first.items()}, 'last': {'%04x' % r: v for r, v in last.items()}}))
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

    print('\nPA6 (thermistor): writers of bit 6 in bank A pin registers')
    for reg in sorted(image):
        if not is_pin_register(reg) or bank(reg) != 0: continue
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            if not (rose | fell) & PA6: continue
            function, file = names[pc]
            print('  %04x %08x %s (%s)' % (reg, pc, function, file))
            if file != EXPERIMENT_FILE or reg == 0x8000: problems.append((reg, file, 'PA6 CHANGED OUTSIDE THE THERMISTOR READ'))

    print('\nbits changed on the pins that must not move (PA3; PB0 PB1 PB5 PB6; PD0 PD13 PD15; PE10 PE11 PE15), any pin register, any writer:')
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
        if 'pb6high' in Path(path).name:      # the abort run: nothing on the printer side may have been written, PA9 included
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
    if len(sys.argv) == 3 and sys.argv[1] == 'aggregate':
        aggregate(sys.argv[2])
    elif len(sys.argv) > 2 and sys.argv[1] == 'list':
        listing(sys.argv[2:])
    elif len(sys.argv) > 4 and sys.argv[1] == 'report' and sys.argv[2] == '--image' and '--doom' in sys.argv:
        split = sys.argv.index('--doom')
        sys.exit(report(sys.argv[3:split], sys.argv[split + 1:]))
    else:
        sys.exit(__doc__)
