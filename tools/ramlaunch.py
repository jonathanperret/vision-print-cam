#!/usr/bin/env python3
"""Load a program's .APX file into the camera's RAM over USB and start it. Nothing is written to the flash.

    .venv/bin/python tools/ramlaunch.py DIR/build/NAME.APX              load and start
    .venv/bin/python tools/ramlaunch.py DIR/build/NAME.APX --dry-run    check the file, print the plan, touch nothing

The .APX file is the one the program's `make` produces, the same as for the memory card (format: appotech-sdk/tools/pack_app.py). It
lists the RAM ranges the program uses and what goes in them; each range is sent once, zeros where the file has nothing, and verified.
Nothing else is written. A file for another board is refused.

Needs the USB broker (sudo .venv/bin/python tools/camusb.py) and the camera on, with a card it accepts, plugged in; --dry-run needs
neither. To get the stock firmware back afterwards: what the image offers (the SDK images power off when POWER is held 3 s;
`tools/apxd.py reboot`), otherwise unplug and power-cycle.
"""
import argparse, json, os, struct, sys, time, zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camusb as U

BOARD = 'vision-211646'
RAM_BASE, RAM_END = 0x02000000, 0x02400000
LOWEST = 0x02080000                             # the lowest address a program may claim, as in the card launcher
HEADER = struct.Struct('<6I32s24s4I')
READ_CHUNK, WRITE_CHUNK = 0x1000, 0x200


def load_apx(path):
    """Check the file; return its build id, entry point and [(address, contents)] for each RAM range."""
    blob = path.read_bytes()
    if len(blob) < HEADER.size or blob[:4] != b'APXA':
        sys.exit(f'{path} is not an .APX file')
    magic, version, header_bytes, entry, window_count, segment_count, board, build, policy, crc, _, _ = HEADER.unpack_from(blob)
    board, build = board.rstrip(b'\0').decode('ascii', 'replace'), build.rstrip(b'\0').decode('ascii', 'replace')
    if version != 1 or not 1 <= window_count <= 8 or not 1 <= segment_count <= 16 \
            or header_bytes != HEADER.size + 8 * window_count + 20 * segment_count or len(blob) < header_bytes:
        sys.exit('unsupported or damaged .APX file')
    if zlib.crc32(blob[:84] + bytes(4) + blob[88:header_bytes]) != crc:
        sys.exit('damaged .APX file: header checksum')
    if board != BOARD:
        sys.exit(f'{path} is for board {board!r}, not {BOARD}: refusing')
    if policy != 1:
        sys.exit('unsupported clock policy')
    ranges, last = [], LOWEST
    for i in range(window_count):
        address, length = struct.unpack_from('<2I', blob, HEADER.size + 8 * i)
        if address < last or address % 4 or address + length > RAM_END:
            sys.exit('RAM ranges overlap or are outside the memory a program may use')
        last = address + length
        ranges.append((address, bytearray(length)))
    started, last = False, 0
    for i in range(segment_count):
        address, size, memory, checksum, offset = struct.unpack_from('<5I', blob, HEADER.size + 8 * window_count + 20 * i)
        data = blob[offset:offset + size]
        if len(data) != size or size > memory or zlib.crc32(data) != checksum:
            sys.exit(f'damaged .APX file: segment at 0x{address:08x}')
        home = [(a, r) for a, r in ranges if a <= address and address + memory <= a + len(r)]
        if not home or address < last:
            sys.exit('a segment overlaps another or is outside the RAM ranges of the program')
        last = address + memory
        start, contents = home[0]
        contents[address - start:address - start + size] = data
        started |= address <= entry < address + size
    if entry % 4 or not started:
        sys.exit('entry point outside the program')
    return build, entry, [(a, bytes(r)) for a, r in ranges]


def read(cam, address, length):
    return cam.read_all(address, length, READ_CHUNK)


def write(cam, address, data, label):
    """Write and read back; only blocks that differ from what is already there are sent."""
    assert RAM_BASE <= address and address + len(data) <= RAM_END
    started, sent = time.monotonic(), 0
    have = read(cam, address, len(data))
    for off in range(0, len(data), WRITE_CHUNK):
        block = data[off:off + WRITE_CHUNK]
        if have[off:off + len(block)] != block:
            cam.cmd_out(bytes([0xCB]) + struct.pack('<III', U.ROM_FN, address + off, 0xFFFFFFFF) + b'\xff' * 3, block)
            sent += len(block)
    if read(cam, address, len(data)) != data:
        raise U.Error(f'{label}: read-back mismatch')
    print(f'  {label}: 0x{address:08x} + {len(data)} bytes, {sent} sent, verified ({time.monotonic() - started:.1f} s)')


def watch_sdk(seconds):
    """After the launch: ask the image who it is (tools/apxd.py; no root needed). The root broker does not see the new device."""
    import apxd
    until, note = time.monotonic() + seconds, None
    while time.monotonic() < until:
        try:
            client = apxd.client()
            try:
                info = client.info()
                print('  the image answers: ' + json.dumps({k: info.get(k) for k in ('board', 'build_id', 'cpu_hz_estimate')}))
                return True
            finally:
                client.transport.close()
        except Exception as exc:
            if repr(exc) != note:
                note = repr(exc)
                print(f'  image not answering yet: {note}')
        time.sleep(0.5)
    return False


def from_running_image(cam):
    """If one of our images is running, send it back to the BootROM loader (which waits only about 3 s) and take the loader."""
    import apxd
    try:
        client = apxd.client()
    except Exception:
        return False
    try:
        board = client.info().get('board', '')
        if not board.startswith(BOARD):
            raise U.Error(f'a {board!r} image is running on the camera, not one for {BOARD}')
        print(f'an image for {board} is running; sending it back to the BootROM loader')
        try:
            client.bootrom()
        except Exception as exc:
            print(f'  no reply to the request ({exc!r}); waiting for the loader anyway')
    finally:
        try:
            client.transport.close()
        except Exception:
            pass
    cam.wait_loader(U.reference_rom())
    return True


def main():
    parser = argparse.ArgumentParser(description='Load a program for the vision-211646 into RAM and start it (see the top of this file)')
    parser.add_argument('apx', type=Path, help='the .APX file')
    parser.add_argument('--dry-run', action='store_true', help='check the file and print the plan; no USB')
    args = parser.parse_args()
    path = args.apx.resolve()
    if not path.is_file():
        sys.exit(f'no file at {path}')
    build, entry, ranges = load_apx(path)
    print(f'{path}\n  board {BOARD}, build {build}')
    for address, contents in ranges:
        print(f'  0x{address:08x}..0x{address + len(contents):08x} {len(contents)} bytes')
    print(f'  entry 0x{entry:08x}. Nothing goes to the flash or the card.')
    if args.dry_run:
        print('dry run: no USB device and no socket is opened')
        return
    cam = U.Cam()
    try:
        if from_running_image(cam):
            pass
        elif '1908:3319' in cam.seen():             # already in the BootROM loader (an image was sent back to it)
            print('the BootROM loader is already on the bus')
            cam.wait_loader(U.reference_rom(), 8)
        else:
            cam.stock_session()
            cam.enter_loader(U.reference_rom())
    except U.Error as exc:
        cam.release()
        sys.exit(f'{exc}\nnothing was changed on the camera')
    try:
        for address, contents in ranges:
            write(cam, address, contents, 'range')
        read(cam, RAM_BASE, 0x2000)                     # as the reference loader does before the jump
        print(f'starting the image at 0x{entry:08x}')
        try:
            cam.cmd(bytes([0xCB]) + struct.pack('<III', U.ROM_FN, RAM_BASE, entry) + b'\xff' * 3, 16, timeout=3000)
        except (U.UsbError, U.ReplyError) as exc:
            print(f'  the loader stopped answering ({exc}), which is expected: the image has taken over USB')
    except U.Error as exc:
        cam.release()
        sys.exit(f'STOPPED before the image was started: {exc}\nthe camera returns to its firmware by itself')
    cam.release()
    if not watch_sdk(int(os.environ.get("RAMLAUNCH_WATCH", "25"))):
        print('the image did not answer over USB in 25 s; look at the screen')
    print('Look at the screen. To return to the stock firmware: hold POWER 3 s, or unplug and power-cycle.')


if __name__ == '__main__':
    main()
