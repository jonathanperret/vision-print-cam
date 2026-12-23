#!/usr/bin/env python3
"""Read-only dump of the Vision Print Camera 211646 (stock USB 0219:3280) over USB.

Reads the on-chip BootROM and the whole SPI flash, twice, and writes nothing to the flash.
Built on the modules of github.com/tbelbek/luxorparts-kdc030d-re (kdc_dump, flstub), with
these differences: the BootROM is compared with the published JT5295 one before any code is
uploaded, the flash payload is built with an empty write window (it rejects every erase and
program request), and any JEDEC id of a 2, 4 or 8 MiB chip is accepted and reported.

Needs the USB broker running (sudo .venv/bin/python tools/camusb.py), or to be run with sudo itself:
    .venv/bin/python tools/camdump.py
Do not interrupt it. A power cycle returns the camera to its normal firmware.
"""
import os, struct, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent      # project root
sys.path.insert(0, str(HERE / 'tools'))
sys.path.insert(0, str(HERE / 'tools' / 'flash-reader'))
import camusb as U
import flstub                                      # the flash reader payload (third-party, see flash-reader/README.md)

try:
    sys.stdout.reconfigure(line_buffering=True)
except Exception:
    pass

ENTRY, REQ, MAGIC = 0x2000, 0x3400, 0x52585041
CHUNK = 480
SIZES = {0x15: 0x200000, 0x16: 0x400000, 0x17: 0x800000}
sha = U.sha


def request(bot, command, address, length):
    """Run one payload request (0 = init + JEDEC, 1 = read) and return (status, data)."""
    assert command in (0, 1)
    bot.sram_write(REQ, struct.pack('<7I', MAGIC, 1, command, address, length, 1, 0))
    bot.launch(ENTRY, REQ)
    status = struct.unpack('<I', bot.rom_read(REQ + 20, 4))[0]
    return status, bot.rom_read(REQ + 28, length)


def read_flash(bot, size, label):
    out = bytearray()
    started = time.monotonic()
    while len(out) < size:
        n = min(CHUNK, size - len(out))
        status, data = request(bot, 1, len(out), n)
        if status != 0 or len(data) != n:
            return bytes(out), f'stopped at 0x{len(out):x}: status 0x{status:x}, {len(data)} bytes'
        out += data
        if len(out) % 0x20000 < CHUNK:
            rate = len(out) / (time.monotonic() - started)
            print(f'  {label}: {len(out) // 1024} / {size // 1024} KiB, {rate / 1024:.0f} KiB/s')
    return bytes(out), None


def main():
    ref = U.reference_rom()
    stamp = time.strftime('%Y%m%d-%H%M%S')
    home = Path(os.path.expanduser('~' + os.environ.get('SUDO_USER', '')))
    outdir = home / 'Backups' / 'print-camera-211646' / f'dump-{stamp}'
    outdir.mkdir(parents=True)
    saved = []

    def save(name, data):
        (outdir / name).write_bytes(data)
        saved.append(name)
        print(f'saved {name}: {len(data)} bytes, sha256 {sha(data)}')

    def finish(code):
        uid, gid = os.environ.get('SUDO_UID'), os.environ.get('SUDO_GID')
        if uid and gid:
            for p in [outdir.parent.parent, outdir.parent, outdir] + [outdir / n for n in saved]:
                try:
                    os.chown(p, int(uid), int(gid))
                except OSError:
                    pass
        print(f'output folder: {outdir}')
        sys.exit(code)

    bot = U.Cam()
    try:
        bot.stock_session()                    # stock descriptors + SDK stamp + INQUIRY must match
        bot.enter_loader(ref)                  # loader fingerprint and BootROM helper code must match
    except U.Error as exc:
        bot.release()
        print(f'{exc}\nnothing was read')
        finish(2)
    rom = bot.read_all(U.ROM_BASE, 0x10000)
    save('bootrom.bin', rom)
    same = rom == ref
    print('BootROM: identical to the published JT5295 BootROM' if same else 'BootROM: DIFFERS from the published JT5295 BootROM')
    if not same:
        print('not uploading any code to a chip with an unknown BootROM; stop')
        bot.release(); finish(2)

    blob = flstub.build(window=(0, 0))        # empty window: every erase/program request is rejected
    bot.sram_write(ENTRY, blob)
    if bot.rom_read(ENTRY, len(blob)) != blob:
        print('payload read-back mismatch; stop')
        bot.release(); finish(2)
    print(f'payload uploaded to RAM and verified ({len(blob)} bytes)')

    status, jedec = request(bot, 0, 0, 3)
    print(f'flash chip JEDEC id {jedec.hex()} (status 0x{status:x})')
    size = SIZES.get(jedec[2]) if status == 0 and jedec[0] not in (0x00, 0xff) else None
    if size is None:
        print('no usable flash id; stop')
        bot.release(); finish(2)
    print(f'flash size {size // 1024} KiB; reading it twice')

    passes = []
    for n in (1, 2):
        data, error = read_flash(bot, size, f'pass {n}')
        if error:
            save(f'flash-{n}.partial', data)
            print(f'pass {n} INCOMPLETE: {error}')
            bot.release(); finish(2)
        save(f'flash-{n}.bin', data)
        passes.append(data)
    bot.release()
    if passes[0] == passes[1]:
        print('RESULT: both passes identical. Power-cycle the camera to return to its firmware.')
        finish(0)
    diff = sum(a != b for a, b in zip(*passes))
    print(f'RESULT: the two passes differ in {diff} bytes; not a trustworthy backup.')
    finish(2)


if __name__ == '__main__':
    main()
