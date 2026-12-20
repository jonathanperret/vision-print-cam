#!/usr/bin/env python3
"""First light for the Vision Print Camera 211646: initialise the screen from the BootROM loader and draw
colour bars. Nothing is written to the flash; a power cycle (or just waiting) returns the stock firmware.

    .venv/bin/python tools/lcdprobe.py                  snapshot the registers, then init + colour bars
    .venv/bin/python tools/lcdprobe.py --snapshot-only  read registers only, change nothing

Needs the USB broker running (sudo .venv/bin/python tools/camusb.py), or to be run with sudo itself.
The camera must be on, with a card it accepts, plugged in (USB 0219:3280), and the card's volume unmounted.
The payload (probe/lcdprobe.c) only accepts the screen path's registers; every value below comes from this
camera's firmware (see AGENTS.md) or from the SDK's Silvergear screen driver, whose routines are identical.
"""
import argparse, json, os, struct, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camusb as U

PAYLOAD = ROOT / 'probe' / 'build' / 'lcdprobe.bin'
DUMP = ROOT / 'dumps' / 'stock-flash.bin'
ENTRY, REQ, MAGIC, MAX_OPS = 0x2000, 0x3400, 0x3150434c, 100
RD, WR, UPD, WAIT, LCD, FILL = 1, 2, 3, 4, 5, 6
PANEL_RECORD, PANEL_TABLE = 0x7e600, 0x7e884
WIDTH, HEIGHT, DIVIDER = 240, 320, 11
SNAPSHOT = [0x4800, 0x8840, 0x8348, 0x887c, 0x886c, 0x8874, 0x8388, 0x8048, 0x8108, 0x8390, 0x8050, 0x8110,
            0x8010, 0x88e0, 0xa800, 0xa804, 0xa808, 0xa80c, 0xa810, 0xa840, 0xa844, 0xa848, 0xa84c, 0xa854,
            0xa85c, 0xc800, 0xc818, 0x880c]
log = {'steps': []}


def panel_table():
    data = DUMP.read_bytes()
    record = data[PANEL_RECORD:PANEL_RECORD + 0x284]
    name = record[0x38:0x48].split(b'\0')[0].decode()
    width, height = struct.unpack_from('<HH', record, 0x38 + 52)
    if (name, width, height, record[0x38 + 40]) != ('nv3030b', WIDTH, HEIGHT, DIVIDER):
        sys.exit(f'unexpected panel record: {name} {width}x{height} divider {record[0x38 + 40]}')
    steps, offset = [], PANEL_TABLE
    while True:
        operation, value = struct.unpack_from('<II', data, offset)
        offset += 8
        if operation == 0xffffffff:
            return steps
        if operation not in (0, 1, 3) or value > 0xffff:
            sys.exit(f'bad panel table entry at 0x{offset - 8:x}')
        steps.append((operation, value))


def run(bot, ops, what):
    """Run one batch of operations in the payload; return the result word of each."""
    results = []
    for first in range(0, len(ops), MAX_OPS):
        part = ops[first:first + MAX_OPS]
        block = struct.pack('<4I', MAGIC, len(part), 0, 0) + b''.join(struct.pack('<4I', *o) for o in part)
        bot.sram_write(REQ, block)
        bot.launch(ENTRY, REQ)
        back = bot.rom_read(REQ, len(block))
        done = struct.unpack_from('<I', back, 8)[0]
        got = [struct.unpack_from('<4I', back, 16 + 16 * i) for i in range(len(part))]
        results += [g[3] for g in got]
        if done != len(part):
            bad = got[done] if done < len(part) else None
            log['steps'].append({'what': what, 'failed_at': first + done, 'op': bad})
            raise RuntimeError(f'{what}: operation {first + done} of {len(ops)} failed: {bad}')
    log['steps'].append({'what': what, 'ops': len(ops)})
    return results


def pm_ops(address, value):
    """One transaction with the power-management chip (same sequence as the SDK's src/power.c)."""
    return [(WAIT, 0x88e0, 0x108, 0), (UPD, 0x88e0, 0x140, 0x140),
            (WR, 0x88ec, address, 0), (WAIT, 0x88e0, 8, 0),
            (WR, 0x88ec, value, 0), (WAIT, 0x88e0, 8, 0),
            (RD, 0x88ec, 0, 0), (UPD, 0x88e0, 0x100, 0)]


def pm_read(bot, address):
    return run(bot, pm_ops(address, 0), f'PM read {address:02x}')[6] & 255


def pm_write(bot, address, value):
    run(bot, pm_ops(address, value), f'PM write {address:02x}={value:02x}')


def snapshot(bot, label):
    values = run(bot, [(RD, spr, 0, 0) for spr in SNAPSHOT], f'snapshot {label}')
    snap = {f'{spr:04x}': f'{v:08x}' for spr, v in zip(SNAPSHOT, values)}
    pm = {f'{a:02x}': f'{pm_read(bot, a):02x}' for a in (0x40, 0x42, 0x44, 0x54, 0x58, 0x5a)}
    log[label] = {'spr': snap, 'pm': pm}
    print(f'registers ({label}):')
    items = list(snap.items())
    for i in range(0, len(items), 6):
        print('   ' + '  '.join(f'{k}={v}' for k, v in items[i:i + 6]))
    print('   power chip: ' + '  '.join(f'{k}={v}' for k, v in pm.items()))


def reset(bot, high):
    if high:   # stock 0x0202be60: dedicated reset output, selector 2
        run(bot, [(UPD, 0x886c, 0x38000403, 0x10000403), (UPD, 0x8874, 0x100, 0)], 'reset high')
    else:
        run(bot, [(UPD, 0x886c, 0x400, 0), (UPD, 0x8874, 0x100, 0x100)], 'reset low')


def backlight(bot, on):
    value = pm_read(bot, 0x54)
    pm_write(bot, 0x55, (value & ~0x40) | (0x40 if on else 0))


def window(x0, y0, x1, y1):
    return [(LCD, 0x2a, 0, 0), (LCD, x0 >> 8, 1, 0), (LCD, x0 & 255, 1, 0), (LCD, x1 >> 8, 1, 0), (LCD, x1 & 255, 1, 0),
            (LCD, 0x2b, 0, 0), (LCD, y0 >> 8, 1, 0), (LCD, y0 & 255, 1, 0), (LCD, y1 >> 8, 1, 0), (LCD, y1 & 255, 1, 0),
            (LCD, 0x2c, 0, 0)]


def init_and_draw(bot, table, after=()):
    # Stop whatever display engine the stock firmware left, mask its interrupt, ungate the LCD clock.
    run(bot, [(WR, 0xa800, 0, 0), (WR, 0xc800, 0, 0), (WR, 0xc818, 0, 0), (WR, 0xc828, 0, 0), (WR, 0xc830, 0, 0),
              (UPD, 0x4800, 0x10, 0), (UPD, 0x8840, 1 << 25, 0)], 'stop inherited display')
    backlight(bot, False)
    # Bus pins and timing: stock 0x020309f8 (mux 16 = 13, PC 0x1fe0, PE 0x16, PE3 input) and 0x02034c3c.
    bus = [(UPD, 0x8348, 0x3c0, 13 << 6)]
    for group, mask in ((2, 0x1fe0), (4, 0x16)):
        bus += [(UPD, 0x8380 + 4 * group, mask, mask), (UPD, 0x8040 + 4 * group, mask, 0), (UPD, 0x8100 + 4 * group, mask, mask)]
    bus += [(UPD, 0x8390, 8, 8), (UPD, 0x8050, 8, 8), (UPD, 0x8110, 8, 8),
            (WR, 0xa804, 0x00809f00, 0), (WR, 0xa808, 6, 0), (WR, 0xa80c, 0x44, 0), (WR, 0xa810, 0x090000ff, 0),
            (WR, 0x887c, (DIVIDER - 1) << 2, 0)]
    bus += [(WR, spr, 0, 0) for spr in range(0xa814, 0xa83c, 4)]
    bus += [(WR, 0xa840, WIDTH, 0), (WR, 0xa844, HEIGHT, 0), (WR, 0xa848, WIDTH - 1, 0), (WR, 0xa84c, HEIGHT - 1, 0),
            (WR, 0xa854, 0, 0)]
    bus += [(WR, spr, 0, 0) for spr in range(0xa85c, 0xa870, 4)]
    bus += [(WR, 0xa800, 0x11, 0)]
    run(bot, bus, 'bus set-up')
    time.sleep(0.02)
    # Reset as the stock firmware does it (0x02002bb0): high 10 ms, low 10, high 50, low 200, high 50.
    for high, ms in ((1, 10), (0, 10), (1, 50), (0, 200), (1, 50)):
        reset(bot, high)
        time.sleep(ms / 1000)
    # The panel's own command table, straight from the dump.
    batch = []
    for operation, value in table:
        if operation == 3:
            if batch:
                run(bot, batch, 'panel table')
                batch = []
            time.sleep(value / 1000)
        else:
            batch.append((LCD, value, operation, 0))
    if batch:
        run(bot, batch, 'panel table')
    if after:                                     # extra command bytes, to try a setting the table does not have
        run(bot, [(LCD, value, 0, 0) for value in after], 'extra commands ' + ' '.join(f'{v:02x}' for v in after))
    print('panel initialised; drawing')
    # Eight bands down the native 240 x 320 frame, then a white square at the native origin.
    colours = [('red', 0xf800), ('green', 0x07e0), ('blue', 0x001f), ('yellow', 0xffe0),
               ('cyan', 0x07ff), ('magenta', 0xf81f), ('white', 0xffff), ('black', 0x0000)]
    band = HEIGHT // len(colours)
    run(bot, window(0, 0, WIDTH - 1, HEIGHT - 1), 'full window')
    for name, colour in colours:
        run(bot, [(FILL, WIDTH * band, colour, 0)], f'band {name}')
    run(bot, window(0, 0, 23, 23) + [(FILL, 24 * 24, 0xffff, 0)], 'origin square')
    backlight(bot, True)
    print('backlight on. Expected: eight bands (red, green, blue, yellow, cyan, magenta, white, black)')
    print('and a small white square in the corner of the red band where the panel has its origin.')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--snapshot-only', action='store_true')
    parser.add_argument('--hold', type=int, default=30, help='seconds to keep the picture up')
    parser.add_argument('--after', default='', help='hex command bytes to send after the panel table, e.g. 20')
    args = parser.parse_args()
    after = list(bytes.fromhex(args.after))
    table = panel_table()
    payload = PAYLOAD.read_bytes()
    print(f'payload {len(payload)} bytes (sha256 {U.sha(payload)[:16]}), panel table {len(table)} entries')
    bot = U.Cam()
    try:
        bot.stock_session()
        bot.enter_loader(U.reference_rom())
    except U.Error as exc:
        bot.release()
        sys.exit(f'{exc}\nnothing was changed on the camera')
    bot.sram_write(ENTRY, payload)
    if bot.rom_read(ENTRY, len(payload)) != payload:
        sys.exit('payload read-back mismatch; stop')
    print('payload uploaded and verified')
    code = 0
    try:
        snapshot(bot, 'before')
        if not args.snapshot_only:
            init_and_draw(bot, table, after)
            snapshot(bot, 'after')
            print(f'holding the picture for {args.hold} s; look at the screen')
            until = time.monotonic() + args.hold
            while time.monotonic() < until:
                bot.rom_read(U.ROM_BASE, 4)      # USB traffic keeps the loader's watchdog fed
                time.sleep(0.2)
    except Exception as exc:                      # report, save the log, and let the camera reboot itself
        print(f'STOPPED: {exc!r}')
        log['error'] = repr(exc)
        code = 2
    bot.release()
    out = ROOT / 'logs' / f'lcdprobe-{time.strftime("%Y%m%d-%H%M%S")}.json'
    out.write_text(json.dumps(log, indent=1))
    uid, gid = os.environ.get('SUDO_UID'), os.environ.get('SUDO_GID')
    if uid and gid:
        os.chown(out, int(uid), int(gid))
    print(f'log: {out}')
    print('done; the camera returns to its firmware by itself within seconds, or after a power cycle')
    sys.exit(code)


if __name__ == '__main__':
    main()
