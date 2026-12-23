#!/usr/bin/env python3
"""Which registers does an image write? From the write trace of the Rust emulator (../../emu-rs/target/release/vpcemu-rs with VPCEMU_WTRACE). Host only.

    VPCEMU_WTRACE=/dev/stdout ../../emu-rs/target/release/vpcemu-rs FILE.APX ... | python3 check_writes.py aggregate out.json
    python3 check_writes.py report --image emu-out/preview-*.json --doom emu-out/doom-*.json
    python3 check_writes.py list emu-out/preview-*.json          every write site with its PC

A trace line is: time, PC, register, stored value before, value written. `aggregate` keeps, per register and per PC, the number of
writes and the union of the bits that changed (before xor written). `report` names the function of every PC with addr2line and checks:

  * writes made by this folder's sensor_stock.c: only the sensor-side registers and bits listed in SENSOR below;
  * writes made by this folder's capture_stock.c: only the capture block's registers and the two bits listed in CAPTURE below;
  * writes made by any other code of the image (the SDK): only registers the DOOM image also writes, and in the pin and clock
    registers only bits the DOOM image also changes;
  * no write at all from main.c or stubs.c.

Bits that never change in any run cannot be seen, so the runs start from different register contents (all pin registers 0, all 1,
and a stock-like state); a masked read-modify-write shows its mask in at least one of them.
"""
import json, subprocess, sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
TOOLCHAIN = ROOT / 'appotech-sdk' / 'toolchain' / 'install' / 'bin'
SENSOR_ELF = HERE / 'build' / 'preview.elf'
DOOM_ELF = ROOT / 'Action_Digital_Kids_Camera_DOOM' / 'firmware' / 'build' / 'vision-211646' / 'doom.elf'

# What sensor_stock.c may write, with the stock routine that does the same (details in sensor_stock.c and re/sensor/sensorid.md).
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
# What capture_stock.c may write (details there). The capture block's own registers are its to write whole.
CAPTURE = {reg: (0xffffffff, 'capture block') for reg in list(range(0xb000, 0xb06c, 4)) + list(range(0xb180, 0xb1ec, 4))}
CAPTURE[0x8840] = (0x08000000, 'clock gate of the capture block, bit 27 (stock 0x0202f40c -> 0x02027730)')
CAPTURE[0x4800] = (0x00004000, 'interrupt mask, bit 14 (stock 0x0202ff28 -> 0x02027104)')
# SDK writes the DOOM image never makes, allowed by name: (file, function) -> reason. 0x1814 is the CPU's data cache
# block-invalidate register (OpenRISC DCBIR); apx_dma_invalidate() writes it for the capture buffers, as the SDK's camera.c
# does (appotech-sdk/src/camera.c, calls after each frame). It is not a peripheral register.
SDK_EXTRA = {0x1814: ('runtime.c', 'apx_dma_invalidate', 'data cache invalidate for the capture buffers, as SDK camera.c')}
BITWISE = lambda reg: 0x8000 <= reg <= 0x83ff or 0x8840 <= reg <= 0x8868      # pins, mux, clock gates, dividers, analog control
FORBIDDEN = {  # pins the image must never change: (bank register group, bits)
    0: 0x0248,   # PA3 motor, PA6 thermistor, PA9 strobe
    1: 0x0062,   # PB1, PB5 latch, PB6 head supply
    3: 0x0001,   # PD0 motor
    4: 0x8c00,   # PE10, PE11 motor, PE15
}


def aggregate(out):
    regs = defaultdict(lambda: defaultdict(lambda: [0, 0, 0]))       # reg -> pc -> [count, changed bits, written bits (or of values)]
    lines = 0
    for line in sys.stdin:
        parts = line.split()
        if len(parts) != 5: continue
        pc, reg, old, new = (int(x, 16) for x in parts[1:])
        entry = regs[reg][pc]
        entry[0] += 1; entry[1] |= old ^ new; entry[2] |= new
        lines += 1
    Path(out).write_text(json.dumps({'%04x' % r: {'%08x' % pc: v for pc, v in pcs.items()} for r, pcs in sorted(regs.items())}))
    print(f'{out}: {lines} writes to {len(regs)} registers', file=sys.stderr)


def load(paths):
    merged = defaultdict(lambda: defaultdict(lambda: [0, 0, 0]))
    for path in paths:
        for reg, pcs in json.loads(Path(path).read_text()).items():
            for pc, (count, changed, written) in pcs.items():
                e = merged[int(reg, 16)][int(pc, 16)]
                e[0] += count; e[1] |= changed; e[2] |= written
    return merged


def where(elf, pcs):
    """pc -> (function, source file name) of the outermost (not inlined) function containing it"""
    pcs = sorted(pcs)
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


def report(image_paths, doom_paths):
    image, doom = load(image_paths), load(doom_paths)
    names = where(SENSOR_ELF, {pc for pcs in image.values() for pc in pcs})
    doom_changed = {reg: 0 for reg in doom}
    for reg, pcs in doom.items():
        for count, changed, written in pcs.values(): doom_changed[reg] |= changed
    problems = []
    print('register  writes  bits changed  by (function, file)                                   verdict')
    for reg in sorted(image):
        by_file = defaultdict(lambda: [0, 0, set()])
        for pc, (count, changed, written) in image[reg].items():
            function, file = names[pc]
            e = by_file[file]; e[0] += count; e[1] |= changed; e[2].add(function)
        for file, (count, changed, functions) in sorted(by_file.items()):
            forbidden = FORBIDDEN.get((reg >> 2) & 15, 0) if is_pin_register(reg) else 0
            bad = True
            if file == 'sensor_stock.c':
                allowed = SENSOR.get(reg)
                if allowed is None: verdict = 'NOT A SENSOR-SIDE REGISTER'
                elif changed & ~allowed[0]: verdict = 'BITS OUTSIDE %08x' % allowed[0]
                elif changed & forbidden: verdict = 'FORBIDDEN PIN BITS %04x' % (changed & forbidden)
                else: verdict, bad = 'sensor side: ' + allowed[1], False
            elif file == 'capture_stock.c':
                allowed = CAPTURE.get(reg)
                if allowed is None: verdict = 'NOT A CAPTURE-SIDE REGISTER'
                elif changed & ~allowed[0]: verdict = 'BITS OUTSIDE %08x' % allowed[0]
                else: verdict, bad = 'capture side: ' + allowed[1], False
            elif file in ('main.c', 'stubs.c'):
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
            print('%04x  %8d  %08x      %-50s %s' % (reg, count, changed, (', '.join(sorted(functions)) + ' (' + file + ')')[:50], verdict))
    # the forbidden pins, whoever writes them
    print('\nbits changed on the pins that must not move (PA3 PA6 PA9, PB1 PB5 PB6, PD0, PE10 PE11 PE15), any pin register:')
    any_forbidden = False
    for reg in sorted(image):
        if not is_pin_register(reg): continue
        bits = FORBIDDEN.get((reg >> 2) & 15, 0)
        changed = 0
        for count, c, written in image[reg].values(): changed |= c
        if changed & bits:
            any_forbidden = True
            print('  %04x: bits %04x changed; the DOOM image changes %04x of them' % (reg, changed & bits, doom_changed.get(reg, 0) & bits))
    if not any_forbidden: print('  none')
    print('\n%d register(s) written; problems: %s' % (len(image), 'none' if not problems else ''))
    for reg, file, verdict in problems: print('  %04x (%s): %s' % (reg, file, verdict))
    return 1 if problems else 0


def listing(paths):
    """every write site: register, PC, number of writes, bits changed, OR of the values written, function, file"""
    image = load(paths)
    names = where(SENSOR_ELF, {pc for pcs in image.values() for pc in pcs})
    print('register  pc        writes    changed   values-or  function (file)')
    for reg in sorted(image):
        for pc, (count, changed, written) in sorted(image[reg].items()):
            print('%04x      %08x %8d  %08x  %08x   %s (%s)' % (reg, pc, count, changed, written, names[pc][0], names[pc][1]))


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
