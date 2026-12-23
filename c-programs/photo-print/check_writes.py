#!/usr/bin/env python3
"""Which registers does the photo-print image write? From the emulator's write trace (../../emu vpcemu with VPCEMU_WTRACE). Host only.
printer4's check (printer_stock.c) merged with preview's (sensor_stock.c, capture_stock.c), plus: what is written while PB6 is high.

    VPCEMU_WTRACE=/dev/stdout ../../emu/target/release/vpcemu build/PHOTO.APX ... | python3 check_writes.py aggregate out.json window|refuse|abort
    python3 check_writes.py report --image emu-out/printer3-*.json --doom printer1/emu-out/doom-*.json
    python3 check_writes.py list emu-out/printer3-*.json          every write site with its PC
    python3 check_writes.py phases emu-out/printer3-*.json        the motor phase sequence over time, against the stock table

A trace line is: time, PC, register, stored value before, value written. `aggregate` keeps, per register and per PC, the number of
writes, the bits that changed, the bits that went 0 -> 1 and 1 -> 0, and per register the value before the first write and the last
value written. `report` names the function of every PC with addr2line and checks:

  * writes made by this folder's printer_stock.c: only the registers and bits listed in PRINTER below, and in the direction given
    there (PB6 only in 0x8004; the motor phases only in their level registers; but pst_cold_setup, their configuration);
  * PA9 (printer4): its bit rises in the level register 0x8000 only by strobe_pulse, never in the pull-up or force-high registers; the
    emulator's head model (check_head.py) checks that each rise happens with PB6 high and how long it lasts;
  * PB5 PD13 PD15 (printer4: latch, clock, data): changed only by printer_stock.c's head_latch, head_shift_pass, head_pins_setup and
    head_pins_restore; 0x8348 bits 0..2 and 0x9094 bit 7 (I2C route and controller) only by i2c_off and the two restores;
  * motor phases PD0 PE10 PA3 PE11 (printer3): changed only by motor_half_step and motor_all_off, only in the level registers, never
    non-zero while PB6 is low, all low before PB6 falls; the sequence of states follows the stock table (0x0204a75c) one entry at a
    time, forward; the number of half-steps per press is the one expected;
  * PB6 (head supply): changed only by printer_stock.c, only in 0x8004, high for at most the window cap each time, low at the end of
    every run; never written in the runs that must refuse or abort;
  * PA9, whoever writes: its bit never rises in the level (0x8000), pull-up (0x8080) or force-high (0x81c0) register, in any run;
  * the pins that must not move (PB0 PB1; PE15): no bit changed in any pin register, by anyone;
    PA6 (thermistor): changed by printer_stock.c only, never in the level register; PA7 (paper / UART TX): changed by printer_stock.c
    and the SDK's UART only, never in the level register by printer_stock.c;
  * writes made by any other code of the image (the SDK): only registers the DOOM image also writes, and in the pin and clock
    registers only bits the DOOM image also changes;
  * writes made by sensor_stock.c: only the sensor-side registers and bits of SENSOR below (preview's list); by capture_stock.c: only
    the capture block and the two bits of CAPTURE (preview's list); PD13/PD15 and the I2C route/controller may also be changed by
    sensor_stock.c (they are the sensor's bus), but no write at all from sensor_stock.c or capture_stock.c happens while PB6 is high;
  * while PB6 is high (every supply window of every run): writes only from printer_stock.c and the SDK files it calls (adc.c for the
    thermistor, watchdog.c, buttons.c for the key poll inside the thermistor wait, runtime.c's tick), nothing from the screen, USB,
    sensor or capture code;
  * no write at all from main.c, photo.c, stubs.c or stock_loops.S;
  * end of run against start of run, every pin register: only PA9 (this experiment), PA7 (the SDK's UART), the screen's pins (PC5..PC12,
    PE1..PE4) and the sensor's bank D pins PD1..PD15 (set up by the sensor start) differ.

    VPCEMU_WTRACE=/dev/stdout ../../emu/target/release/vpcemu build/PHOTO.APX ... | python3 check_writes.py aggregate out.json [expect]
expect = "steps:H1,H2,..." (one PB6 window per press, H half-steps in each: print + feed), "refuse" (PB6 must not be written, bank A config
writes allowed) or "abort" (no write from printer_stock.c but pst_strobe_low: PA9 low).

Bits that never change in any run cannot be seen, so the runs start from different register contents (all pin registers 0, all 1,
and a stock-like state); a masked read-modify-write shows its mask in at least one of them.
"""
import json, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
TOOLCHAIN = ROOT / 'appotech-sdk' / 'toolchain' / 'install' / 'bin'
IMAGE_ELF = HERE / 'build' / 'photo-print.elf'
DOOM_ELF = ROOT / 'Action_Digital_Kids_Camera_DOOM' / 'firmware' / 'build' / 'vision-211646' / 'doom.elf'
EXPERIMENT_FILE = 'printer_stock.c'
SILENT_FILES = ('main.c', 'photo.c', 'stubs.c', 'stock_loops.S')
SENSOR_FILE, CAPTURE_FILE = 'sensor_stock.c', 'capture_stock.c'

PA9, PA7, PA6, PB6, PB5, PD13, PD15 = 0x200, 0x080, 0x040, 0x040, 0x020, 0x2000, 0x8000
PA3, PD0, PE10, PE11 = 0x008, 0x001, 0x400, 0x800
MOTOR_BITS = {0x8000: PA3, 0x800c: PD0, 0x8010: PE10 | PE11}          # level registers of banks A, D, E
MOTOR_FUNCTIONS = ('motor_half_step', 'motor_all_off')
# stock half-step table (0x0204a75c), bit 0 PD0, 1 PE10, 2 PA3, 3 PE11 (printer_stock.c pst_half_step_table)
TABLE = [0x5, 0x4, 0x6, 0x2, 0xa, 0x8, 0x9, 0x1]
CAP_SECONDS = 18.000       # PST_SUPPLY_CAP_MS in printer_stock.h
MOTION_CAP_SECONDS = 17.000 # PST_PRINT_CAP_MS + PST_MOTION_CAP_MS
# What printer_stock.c may write: register -> (bits that may rise, bits that may fall, what). Stock addresses in NOTES.md.
PRINTER = {
    0x8000: (PA9 | PA3 | PA7 | PA6, PA9 | PA3 | PA7 | PA6, 'bank A level: PA9 strobe (0x02049a00) and low (0x0204ab30), PA3 phase (0x0204a75c); PA6 PA7 written back as read'),
    0x8004: (PB6 | PB5, PB6 | PB5, 'bank B level: PB6 supply on (0x0204aef4) and off (0x0204a4d0, 0x0204b008); PB5 latch pulse (0x0204adc4..0x0204adec)'),
    0x800c: (PD0 | PD13 | PD15, PD0 | PD13 | PD15, 'bank D level: PD0 phase (0x0204a75c); PD13 clock, PD15 data (0x0204ad6c..0x0204adbc, 0x0204af24, 0x0204af48), back'),
    0x804c: (PD13 | PD15, PD13 | PD15, 'bank D direction: PD13 PD15 outputs (0x0204af14, 0x0204af38), and back'),
    0x808c: (PD13 | PD15, PD13 | PD15, 'bank D pull-up: off, and back'),
    0x80cc: (PD13 | PD15, PD13 | PD15, 'bank D pull-down: off, and back'),
    0x810c: (PD13 | PD15, PD13 | PD15, 'bank D 0x8100 (function): cleared, and back'),
    0x814c: (PD13 | PD15, PD13 | PD15, 'bank D 0x8140: cleared, and back'),
    0x81cc: (PD13 | PD15, PD13 | PD15, 'bank D force-high: off, and back'),
    0x820c: (PD13 | PD15, PD13 | PD15, 'bank D force-low: off, and back'),
    0x838c: (PD13 | PD15, PD13 | PD15, 'bank D 0x8380: set, and back'),
    0x8348: (0x7, 0x7, 'pin route: I2C route (bits 0..2) off before a print (0x0202b664 -> 0x020281b0), and back'),
    0x9094: (0x80, 0x80, 'I2C controller: off before a print (0x0202b674), and back'),
    0x8010: (PE10 | PE11, PE10 | PE11, 'bank E level: PE10 PE11 phases (stock 0x0204a75c, 0x0204a454)'),
    0x8040: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A direction: PA9 output, PA6 PA7 input (0x02049a64, 0x0204aee0) and back'),
    0x8080: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A pull-up: PA9 PA7 off, PA6 on, and back'),
    0x80c0: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A pull-down: off, and back'),
    0x8100: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A 0x8100 (function): cleared, and back'),
    0x8140: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A 0x8140: cleared, and back'),
    0x81c0: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A force-high: off, and back'),
    0x8200: (PA6 | PA7, PA9 | PA6 | PA7, 'bank A force-low: off, and back'),
    0x8380: (PA9 | PA6 | PA7, PA6 | PA7, 'bank A 0x8380: PA9 PA6 PA7 set, PA6 PA7 back'),
}
# The pins pst_cold_setup makes outputs as the stock boot does (0x0204a9dc) when that has not run: by bank, in the configuration registers
SETUP_FUNCTION = 'pst_cold_setup'
SETUP_PINS = {0: PA3, 1: PB5 | PB6, 3: PD0, 4: PE10 | PE11}
for _bank, _bits in SETUP_PINS.items():
    for _base in (0x8040, 0x8080, 0x80c0, 0x8100, 0x8140, 0x81c0, 0x8200, 0x8380):
        _rise, _fall, _what = PRINTER.get(_base + 4 * _bank, (0, 0, 'bank %s 0x%04x' % ('ABCDE'[_bank], _base)))
        PRINTER[_base + 4 * _bank] = (_rise | (_bits if _base == 0x8380 else 0), _fall | (0 if _base == 0x8380 else _bits), _what + '; pst_cold_setup')
# preview's lists: what sensor_stock.c and capture_stock.c may write (details in those files and ../preview/check_writes.py)
SENSOR = {
    0x8868: (0x00001fbf, 'selector 1: bit 12 and code 11:7 (stock 0x02027654); selector 0: bit 5 and code 4:0 (stock 0x0202762c)'),
    0x8348: (0x00000c07, 'pin mux selectors 15 (MCLK) and 18 (I2C) (stock 0x02028168, 0x020281b0)'),
    0x8850: (0x04000000, 'MCLK clock bit 26 (stock 0x0202f440..64)'),
    0x8848: (0x00000020, 'MCLK source bit 5 (stock 0x0202f498)'),
    0x884c: (0x00001f00, 'MCLK divider (stock 0x0202f4ac..d4)'),
    0x9090: (0xffffffff, 'I2C divider (stock 0x0202b620)'),
    0x9094: (0x00000080, 'I2C enable (stock 0x0202b630)'),
    0x90a0: (0xffffffff, 'I2C command (stock 0x0202b68c..0x0202b7bc)'),
    0x909c: (0xffffffff, 'I2C data out (stock 0x0202b73c)'),
    0x800c: (0x0000a002, 'bank D level: PD1, PD13, PD15'),
    0x804c: (0x0000fffe, 'bank D direction: PD1..PD15'),
    0x808c: (0x0000a002, 'bank D pull-up: PD1, PD13, PD15'),
    0x80cc: (0x0000a002, 'bank D pull-down: PD1, PD13, PD15'),
    0x810c: (0x0000fffe, 'bank D function: PD1..PD15'),
    0x814c: (0x00000002, 'bank D 0x8140 register: PD1'),
    0x81cc: (0x00000002, 'bank D force-high: PD1'),
    0x820c: (0x00000002, 'bank D force-low: PD1'),
    0x838c: (0x0000a002, 'bank D 0x8380 register: PD1, PD13, PD15'),
}
CAPTURE = {reg: (0xffffffff, 'capture block') for reg in list(range(0xb000, 0xb06c, 4)) + list(range(0xb180, 0xb1ec, 4))}
CAPTURE[0x8840] = (0x08000000, 'clock gate of the capture block, bit 27 (stock 0x0202f40c -> 0x02027730)')
CAPTURE[0x4800] = (0x00004000, 'interrupt mask, bit 14 (stock 0x0202ff28 -> 0x02027104)')
# SDK writes the DOOM image never makes, allowed by name: register -> (file, function, reason) (preview's)
SDK_EXTRA = {0x1814: ('runtime.c', 'apx_dma_invalidate', 'data cache invalidate for the capture buffers, as SDK camera.c')}
# files whose writes may happen while PB6 is high (printer_stock.c and what it calls)
DURING_SUPPLY_FILES = (EXPERIMENT_FILE, 'adc.c', 'watchdog.c', 'buttons.c', 'runtime.c')
BITWISE = lambda reg: 0x8000 <= reg <= 0x83ff or 0x8840 <= reg <= 0x8868      # pins, mux, clock gates, dividers, analog control
FORBIDDEN = {  # pins nobody may change: bank -> bits (the motor phases, PB6, PA9 and the head pins: their own rules)
    1: 0x0003,   # PB0 lamp, PB1
    4: 0x8000,   # PE15
}
HEAD_PINS = {1: PB5, 3: PD13 | PD15}      # latch, clock, data: printer_stock.c's head functions only
HEAD_FUNCTIONS = ('head_latch', 'head_shift_pass', 'head_pins_setup', 'head_pins_restore', SETUP_FUNCTION)
I2C_REGS = {0x8348: (0x7, ('i2c_off', 'i2c_route_restore')), 0x9094: (0x80, ('i2c_off', 'i2c_controller_restore'))}
LEVEL_A_WRITERS = ('motor_half_step', 'motor_all_off', 'strobe_pulse', 'pst_job', 'print_lines')   # write 0x8000 back with PA6 PA7 as read
SHIFT_FUNCTION = 'head_shift_pass'
END_MAY_DIFFER = {0: PA9 | 0x80, 2: 0x1fe0, 3: 0xfffe, 4: 0x001e}     # end of run against start: PA9, PA7 (UART), PC5..PC12 and PE1..PE4 (screen), PD1..PD15 (sensor)


def function_range(elf, name):
    """address range of one function (any GCC clone of it) from the symbol table"""
    out = subprocess.run([str(TOOLCHAIN / 'or1k-appotech-elf-nm'), '-S', str(elf)], capture_output=True, text=True, check=True).stdout
    for line in out.split('\n'):
        f = line.split()
        if len(f) == 4 and f[3].split('.')[0] == name: return int(f[0], 16), int(f[0], 16) + int(f[1], 16)
    return 0, 0


def aggregate(out, expect):
    regs = defaultdict(lambda: defaultdict(lambda: [0, 0, 0, 0, 0]))  # reg -> pc -> [count, changed, or of values, rose, fell]
    first, last, lines, pb6, events = {}, {}, 0, [], []
    supply_on, during = False, defaultdict(int)                       # photo-print: PCs that write while PB6 is high, with counts
    shift_lo, shift_hi = function_range(IMAGE_ELF, SHIFT_FUNCTION)     # printer4: its ~1.2 million writes are counted, not listed as events
    for line in sys.stdin:
        parts = line.split()
        if len(parts) != 5: continue
        pc, reg, old, new = (int(x, 16) for x in parts[1:])
        if reg == 0x8004 and (old ^ new) & PB6: pb6.append((float(parts[0]), (new >> 6) & 1, pc))
        if supply_on or (reg == 0x8004 and new & PB6): during['%08x' % pc] += 1
        if reg == 0x8004: supply_on = bool(new & PB6)
        if reg in (0x8000, 0x8004, 0x800c, 0x8010) and not shift_lo <= pc < shift_hi: events.append((float(parts[0]), reg, old, new, pc))    # every write but the shift's
        e = regs[reg][pc]
        e[0] += 1; e[1] |= old ^ new; e[2] |= new; e[3] |= ~old & new; e[4] |= old & ~new
        first.setdefault(reg, old); last[reg] = new
        lines += 1
    Path(out).write_text(json.dumps({'writes': {'%04x' % r: {'%08x' % pc: v for pc, v in pcs.items()} for r, pcs in sorted(regs.items())},
                                     'first': {'%04x' % r: v for r, v in first.items()}, 'last': {'%04x' % r: v for r, v in last.items()},
                                     'pb6': pb6, 'events': events, 'expect': expect, 'during_supply': during}))
    print(f'{out}: {lines} writes to {len(regs)} registers', file=sys.stderr)


def load(paths):
    merged = defaultdict(lambda: defaultdict(lambda: [0, 0, 0, 0, 0]))
    for path in paths:
        data = json.loads(Path(path).read_text())
        for reg, pcs in (data['writes'] if 'writes' in data else data).items():
            for pc, values in pcs.items():
                e = merged[int(reg, 16)][int(pc, 16)]
                if len(values) == 3: values = [values[0], values[1], values[2], values[1], values[1]]    # preview's format: rose/fell unknown, = changed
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
            elif file == SENSOR_FILE:
                allowed = SENSOR.get(reg)
                forbidden = (FORBIDDEN.get(bank(reg), 0) | {0: PA3 | PA6 | PA7 | PA9, 1: PB5 | PB6, 3: PD0, 4: PE10 | PE11}.get(bank(reg), 0)) if is_pin_register(reg) else 0
                if allowed is None: verdict = 'NOT A SENSOR-SIDE REGISTER'
                elif changed & ~allowed[0]: verdict = 'BITS OUTSIDE %08x' % allowed[0]
                elif changed & forbidden: verdict = 'PRINTER PIN BITS %04x' % (changed & forbidden)
                else: verdict, bad = 'sensor side: ' + allowed[1], False
            elif file == CAPTURE_FILE:
                allowed = CAPTURE.get(reg)
                if allowed is None: verdict = 'NOT A CAPTURE-SIDE REGISTER'
                elif changed & ~allowed[0]: verdict = 'BITS OUTSIDE %08x' % allowed[0]
                else: verdict, bad = 'capture side: ' + allowed[1], False
            elif file in SILENT_FILES:
                verdict = 'WRITE FROM ' + file
            elif reg in SDK_EXTRA and file == SDK_EXTRA[reg][0] and functions == {SDK_EXTRA[reg][1]}:
                verdict, bad = 'allowed: ' + SDK_EXTRA[reg][2], False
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
        risers = sorted({names[pc][0] + ' (' + names[pc][1] + ')' for pc, (count, changed, written, r, f) in image.get(reg, {}).items() if r & PA9})
        fell = any(f & PA9 for count, changed, written, r, f in image.get(reg, {}).values())
        print('  %04x %-10s rose: %s   fell: %s' % (reg, label, ', '.join(risers) or 'never', 'yes' if fell else 'never'))
        if reg != 0x8000 and risers: problems.append((reg, '-', 'PA9 BIT ROSE'))
        if reg == 0x8000 and risers and risers != ['strobe_pulse (%s)' % EXPERIMENT_FILE]: problems.append((reg, '-', 'PA9 ROSE OUTSIDE strobe_pulse: %s' % risers))

    print('\nPB5 PD13 PD15 (latch, clock, data) and the I2C route/controller: writers of their bits, all runs')
    for reg in sorted(image):
        bits = HEAD_PINS.get(bank(reg), 0) if is_pin_register(reg) else I2C_REGS.get(reg, (0,))[0]
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            if not changed & bits: continue
            function, file = names[pc]
            print('  %04x %08x bits %04x %s (%s) writes %d' % (reg, pc, changed & bits, function, file, count))
            allowed = HEAD_FUNCTIONS if is_pin_register(reg) else I2C_REGS[reg][1]
            if file == SENSOR_FILE: continue          # the sensor's bus set-up (its rules above; never while PB6 is high, checked below)
            if file != EXPERIMENT_FILE or function.split('.')[0] not in allowed: problems.append((reg, file, 'HEAD PIN / I2C BIT CHANGED BY %s' % function))

    print('\nPA6 (thermistor) and PA7 (paper sensor / UART TX): writers of bits 6 and 7 in bank A pin registers')
    for reg in sorted(image):
        if not is_pin_register(reg) or bank(reg) != 0: continue
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            bits = (rose | fell) & (PA6 | PA7)
            if not bits: continue
            function, file = names[pc]
            print('  %04x %08x bits %03x %s (%s)' % (reg, pc, bits, function, file))
            # 0x8000: PA6 and PA7 may only be written back as read by the phase writes of PA3 (check_disasm.py proves "as read")
            level_ok = reg != 0x8000 or function in LEVEL_A_WRITERS
            if bits & PA6 and (file != EXPERIMENT_FILE or not level_ok): problems.append((reg, file, 'PA6 CHANGED OUTSIDE THE THERMISTOR READ'))
            if bits & PA7 and not (file == 'uart.c' or (file == EXPERIMENT_FILE and level_ok)): problems.append((reg, file, 'PA7 CHANGED BY ' + file))

    print('\nPB6 (head supply): writers of bit 6 in bank B pin registers, all runs')
    for reg in sorted(image):
        if not is_pin_register(reg) or bank(reg) != 1: continue
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            if not changed & PB6: continue
            function, file = names[pc]
            print('  %04x %08x %s (%s) rose %s fell %s' % (reg, pc, function, file, 'yes' if rose & PB6 else 'no', 'yes' if fell & PB6 else 'no'))
            if file != EXPERIMENT_FILE or (reg != 0x8004 and function != SETUP_FUNCTION): problems.append((reg, file, 'PB6 CHANGED OUTSIDE pb6_high/pb6_low'))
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
        if expect.startswith('steps:') and len(windows) != len(expect[6:].split(',')):
            problems.append((0x8004, name, 'EXPECTED %d SUPPLY WINDOWS, GOT %d' % (len(expect[6:].split(',')), len(windows))))
        if expect in ('refuse', 'abort') and events: problems.append((0x8004, name, 'PB6 WRITTEN IN A RUN THAT MUST NOT RAISE IT'))
        if expect == 'abort':
            mine = load([path]); here = where(IMAGE_ELF, {pc for pcs in mine.values() for pc in pcs})
            n = sum(1 for reg, pcs in mine.items() for pc in pcs if here[pc][1] == EXPERIMENT_FILE and here[pc][0] != 'pst_strobe_low')
            print('      abort run: %d write sites from %s other than pst_strobe_low (PA9 low)' % (n, EXPERIMENT_FILE))
            if n: problems.append((0, name, 'WRITES FROM %s IN THE ABORT RUN' % EXPERIMENT_FILE))
            m = sum(1 for reg, pcs in mine.items() for pc in pcs if here[pc][1] in (SENSOR_FILE, CAPTURE_FILE))
            print('      abort run: %d write sites from %s and %s' % (m, SENSOR_FILE, CAPTURE_FILE))
            if m: problems.append((0, name, 'SENSOR OR CAPTURE WRITES IN THE ABORT RUN'))

    print('\nwrites made while PB6 is high, all runs (function, file: writes)')
    during = defaultdict(int)
    for path in image_paths:
        for pc, n in json.loads(Path(path).read_text()).get('during_supply', {}).items(): during[int(pc, 16)] += n
    here = where(IMAGE_ELF, set(during))
    by_function = defaultdict(int)
    for pc, n in during.items(): by_function[here[pc]] += n
    for (function, file), n in sorted(by_function.items(), key=lambda kv: (kv[0][1], kv[0][0])):
        ok = file in DURING_SUPPLY_FILES
        print('  %-28s %-18s %9d%s' % (function, file, n, '' if ok else '   NOT ALLOWED WHILE PB6 IS HIGH'))
        if not ok: problems.append((0x8004, file, 'WRITE BY %s WHILE PB6 IS HIGH' % function))
    if not by_function: print('  none (PB6 never raised)')

    print('\nmotor phases (PA3, PD0, PE10, PE11): writers of their bits in any pin register, all runs')
    for reg in sorted(image):
        if not is_pin_register(reg): continue
        bits = {0: PA3, 3: PD0, 4: PE10 | PE11}.get(bank(reg), 0)
        for pc, (count, changed, written, rose, fell) in sorted(image[reg].items()):
            if not changed & bits: continue
            function, file = names[pc]
            print('  %04x %08x bits %03x %s (%s) rose %03x fell %03x' % (reg, pc, changed & bits, function, file, rose & bits, fell & bits))
            if file != EXPERIMENT_FILE or function not in (MOTOR_FUNCTIONS if reg in MOTOR_BITS else (SETUP_FUNCTION,)):
                problems.append((reg, file, 'MOTOR PHASE CHANGED OUTSIDE motor_half_step/motor_all_off OR NOT IN A LEVEL REGISTER'))
    print('  sequence per run (motor_analysis):')
    for path in image_paths:
        text, found = motor_analysis(path, names_for(path))
        for line in text: print('    ' + line)
        problems.extend(found)

    print('\nbits changed on the pins that must not move (PB0 PB1; PE15), any pin register, any writer:')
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
        cold = any(names.get(int(pc, 16), ('',))[0] == SETUP_FUNCTION for pcs in data['writes'].values() for pc in pcs)
        for reg, before in sorted(data['first'].items()):
            r = int(reg, 16)
            if not is_pin_register(r): continue
            after = data['last'][reg]
            if r == 0x8000: strobe = (before >> 9 & 1, after >> 9 & 1)
            extra = (before ^ after) & ~END_MAY_DIFFER.get(bank(r), 0) & ~(SETUP_PINS.get(bank(r), 0) if cold else 0)
            if before != after: lines.append('%s %04x>%04x%s' % (reg, before, after, ' UNEXPLAINED %04x' % extra if extra else ''))
            if extra: problems.append((r, Path(path).name, 'END STATE DIFFERS FROM START: %04x' % extra))
        if strobe is None or strobe[1]: problems.append((0x8000, Path(path).name, 'PA9 DOES NOT END LOW'))     # every run, the abort run included (printer4)
        print('  %-28s PA9 level %s; differ: %s' % (Path(path).stem, 'not written' if strobe is None else '%d>%d' % strobe, ', '.join(lines) or 'nothing'))

    print('\n%d register(s) written; problems: %s' % (len(image), 'none' if not problems else ''))
    for reg, file, verdict in problems: print('  %04x (%s): %s' % (reg, file, verdict))
    return 1 if problems else 0


def names_for(path):
    data = json.loads(Path(path).read_text())
    return where(IMAGE_ELF, {e[4] for e in data.get('events', [])})


def phase_state(levels):
    a, d, e = levels.get(0x8000, 0), levels.get(0x800c, 0), levels.get(0x8010, 0)
    return (1 if d & PD0 else 0) | (2 if e & PE10 else 0) | (4 if a & PA3 else 0) | (8 if e & PE11 else 0)


def motor_analysis(path, names, trace=None):
    """-> (summary lines, problems). Rebuilds PB6 and the four phases from every write of the run, groups the phase writes into
    half-steps (writes less than 20 us apart), and checks them against the stock table. trace: list to receive one line per group."""
    data = json.loads(Path(path).read_text())
    name, expect = Path(path).stem, data.get('expect', '')
    expected = [int(x) for x in expect[6:].split(',')] if expect.startswith('steps:') else []
    levels = {int(r, 16): v for r, v in data['first'].items() if int(r, 16) in (0x8000, 0x8004, 0x800c, 0x8010)}
    problems, groups, current = [], [], None
    windows, window = [], None          # per PB6 window: list of half-step groups
    for t, reg, old, new, pc in data.get('events', []):
        function = names.get(pc, ('?', '?'))[0]
        before_pb6, before_phases = levels.get(0x8004, 0) & PB6, phase_state(levels)
        levels[reg] = new
        pb6, phases = levels[0x8004] & PB6 if 0x8004 in levels else 0, phase_state(levels)
        if reg == 0x8004 and before_pb6 != pb6:
            if pb6: window = {'on': t, 'steps': [], 'offs': []}
            else:
                if phases: problems.append((0x8004, name, 'PB6 FELL WITH PHASES %x ON at %.6f' % (phases, t)))
                if window: window['off'] = t; windows.append(window)
                window = None
        if phases & ~before_phases and not pb6: problems.append((reg, name, 'PHASE RAISED WHILE PB6 LOW at %.6f (%s)' % (t, function)))
        if reg in MOTOR_BITS and function in MOTOR_FUNCTIONS:
            if current and t - current['t_last'] < 20e-6 and current['function'] == function: current['t_last'] = t; current['state'] = phases; current['writes'] += 1
            else:
                current = {'t': t, 't_last': t, 'function': function, 'state': phases, 'writes': 1}
                groups.append(current)
                if window is not None: (window['steps'] if function == 'motor_half_step' else window['offs']).append(current)
                elif function == 'motor_half_step': problems.append((reg, name, 'HALF-STEP OUTSIDE A PB6 WINDOW at %.6f' % t))
    if window is not None: problems.append((0x8004, name, 'RUN ENDS WITH PB6 HIGH'))
    # sequence against the stock table, continuing across windows as the image's motor_next_index does
    index, lines, short, long_ = 0, [], [], []
    for n, w in enumerate(windows):
        steps = w['steps']
        for k, g in enumerate(steps):
            if g['writes'] != 4: problems.append((0, name, 'HALF-STEP OF %d WRITES at %.6f' % (g['writes'], g['t'])))
            if g['state'] != TABLE[index]: problems.append((0, name, 'STATE %x AT %.6f, STOCK TABLE ENTRY %d IS %x' % (g['state'], g['t'], index, TABLE[index])))
            g['index'] = index
            index = (index + 1) % 8
            if k: (long_ if k % 4 == 0 else short).append(g['t'] - steps[k - 1]['t'])
        if any(g['state'] for g in w['offs'][1:] if g['t'] > (steps[-1]['t'] if steps else 0)):
            problems.append((0, name, 'PHASES-OFF GROUP LEFT A PHASE ON'))
        last_off = w['offs'][-1] if w['offs'] else None
        if steps and (last_off is None or last_off['t'] < steps[-1]['t'] or last_off['state']):
            problems.append((0, name, 'NO PHASES-OFF AFTER THE LAST HALF-STEP OF WINDOW %d' % n))
        hold = (last_off['t'] - steps[-1]['t']) if steps and last_off else 0
        motion = (steps[-1]['t'] - steps[0]['t']) if steps else 0
        lines.append('%s window %d: PB6 %.6f +%.3f ms, %d half-steps (%d lines), first entry %s, motion %.1f ms, last phase held %.2f ms, phases-off writes %d' % (
            name, n, w['on'], (w['off'] - w['on']) * 1e3, len(steps), len(steps) // 4, steps[0]['index'] if steps else '-', motion * 1e3, hold * 1e3, len(w['offs'])))
        if n < len(expected) and len(steps) != expected[n]:
            problems.append((0, name, 'WINDOW %d: %d HALF-STEPS, EXPECTED %d' % (n, len(steps), expected[n])))
        if motion > MOTION_CAP_SECONDS: problems.append((0, name, 'MOTION LONGER THAN THE CAP'))
    gaps = sorted(short + long_)
    if gaps: lines.append('%s intervals between half-steps: %d, %.3f..%.3f ms, median %.3f ms (print: passes 0 and 16 of each half-line; feed: stock 50 and 170 units)' % (
        name, len(gaps), gaps[0] * 1e3, gaps[-1] * 1e3, gaps[len(gaps) // 2] * 1e3))
    if not expected and any(w['steps'] for w in windows): problems.append((0, name, 'MOTION IN A RUN THAT MUST NOT MOVE'))
    if trace is not None:
        previous = None
        for g in groups:
            trace.append('%s %.6f %-16s %s%s%s%s %s %s' % (name, g['t'], g['function'], g['state'] & 1, g['state'] >> 1 & 1, g['state'] >> 2 & 1, g['state'] >> 3 & 1,
                         ('entry %d' % g['index']) if 'index' in g else 'off    ', '+%.3f ms' % ((g['t'] - previous) * 1e3) if previous is not None else ''))
            previous = g['t']
    return lines, problems


def phases(paths):
    print('run time(s) function PD0 PE10 PA3 PE11, stock table entry, time since the previous group')
    print('stock table (0x0204a75c): ' + ' '.join('%d:%d%d%d%d' % (i, t & 1, t >> 1 & 1, t >> 2 & 1, t >> 3 & 1) for i, t in enumerate(TABLE)))
    status = 0
    for path in paths:
        trace = []
        lines, problems = motor_analysis(path, names_for(path), trace)
        for line in lines: print('# ' + line)
        for p in problems: print('# PROBLEM: %s' % (p,)); status = 1
        for line in trace: print(line)
    return status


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
    elif len(sys.argv) > 2 and sys.argv[1] == 'phases':
        sys.exit(phases(sys.argv[2:]))
    elif len(sys.argv) > 2 and sys.argv[1] == 'list':
        listing(sys.argv[2:])
    elif len(sys.argv) > 4 and sys.argv[1] == 'report' and sys.argv[2] == '--image' and '--doom' in sys.argv:
        split = sys.argv.index('--doom')
        sys.exit(report(sys.argv[3:split], sys.argv[split + 1:]))
    else:
        sys.exit(__doc__)
