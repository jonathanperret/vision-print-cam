#!/usr/bin/env python3
"""Load the DOOM build for the Vision Print Camera 211646 into RAM over USB and start it.

    .venv/bin/python tools/doomlaunch.py            build/vision-211646 image + the E1M1 WAD of the reference project
    .venv/bin/python tools/doomlaunch.py --dry-run  everything except the camera: check the files and print the plan

Nothing is written to the flash. Needs the USB broker (sudo .venv/bin/python tools/camusb.py) and the camera on, with a card
it accepts, plugged in. Same steps as the reference project's `apxtool sdk launch` (tools/python/apxtool/sdk.py), over
tools/camusb.py: enter the BootROM loader, clear the RAM windows the image claims, write and verify its segments, write
the WAD and its footer where the game looks for them, start the image. It refuses any manifest that is not for this board.

To get the stock firmware back: hold POWER for 3 s in the game if the key mapping is right, otherwise unplug and power-cycle.
"""
import argparse, hashlib, json, os, struct, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camusb as U

DOOM = ROOT / 'Action_Digital_Kids_Camera_DOOM'
MANIFEST = DOOM / 'firmware' / 'build' / 'vision-211646' / 'doom.manifest.json'
WAD = DOOM / 'wad' / 'doom1_e1m1.wad'
BOARD = 'vision-211646'
RAM_BASE, RAM_END = 0x02000000, 0x02400000
WAD_BASE, WAD_END, FOOTER = 0x02000000, 0x02180000, 16      # firmware/linker/doom.ld WAD_RAM, port/w_sd_wad.c
# The windows an image may claim (apxtool/sdk.py RESERVATIONS and the four optional ones).
WINDOWS = ([0x02180000, 0x20000], [0x02200000, 0x4000], [0x02210000, 0x10000], [0x02220000, 0xc0000],
           [0x02080000, 0x80000], [0x022e0000, 0x120000])
READ_CHUNK, WRITE_CHUNK = 0x1000, 0x200


def load_manifest(path):
    """The reference loader's checks (schema, hashes, segments inside the claimed windows), plus the board."""
    m = json.loads(path.read_text())
    if m.get('board') != BOARD:
        sys.exit(f'{path} is for board {m.get("board")!r}, not {BOARD}: refusing')
    if m.get('schema_version') != 1 or m.get('protocol') != 1 or m.get('clock_policy') != 'sdk-pll1-144':
        sys.exit('unsupported manifest')
    windows = m['reservations']
    if any(w not in [list(x) for x in WINDOWS] for w in windows):
        sys.exit('the image claims RAM outside the known windows')
    images, ranges = [], []
    for seg in m['segments']:
        data = (path.parent / Path(seg['file']).name).read_bytes()
        address, size = seg['address'], seg['memory_bytes']
        if len(data) != seg['bytes'] or len(data) > size or hashlib.sha256(data).hexdigest() != seg['sha256']:
            sys.exit(f'segment {seg["file"]}: length or hash mismatch; rebuild')
        if not any(base <= address and address + size <= base + length for base, length in windows):
            sys.exit('segment outside the claimed windows')
        if any(address < end and address + size > start for start, end in ranges):
            sys.exit('overlapping segments')
        ranges.append((address, address + size))
        images.append((address, data))
    entry = m['entry']
    if entry % 4 or not any(a <= entry < a + len(d) for a, d in images):
        sys.exit('entry point outside the image')
    return m, images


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


def watch_sdk(cam, seconds):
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
    parser = argparse.ArgumentParser()
    parser.add_argument('manifest', nargs='?', type=Path, default=MANIFEST)
    parser.add_argument('--wad', type=Path, default=WAD)
    parser.add_argument('--no-wad', action='store_true', help='do not send a WAD (the game then asks the card for DOOM.WAD)')
    parser.add_argument('--dry-run', action='store_true')
    args = parser.parse_args()
    manifest, images = load_manifest(args.manifest.resolve())
    wad = b'' if args.no_wad else args.wad.read_bytes()
    if wad and (wad[:4] != b'IWAD' or len(wad) > WAD_END - WAD_BASE - FOOTER):
        sys.exit('not an IWAD, or too large for the WAD buffer')
    footer = struct.pack('<4sIII', b'DWAD', len(wad), ~len(wad) & 0xffffffff, 0) if wad else bytes(FOOTER)
    print(f'image {manifest["build_id"]} for {manifest["board"]}, entry 0x{manifest["entry"]:08x}')
    for address, data in images:
        print(f'  segment 0x{address:08x} {len(data)} bytes')
    print(f'  WAD {args.wad.name if wad else "none"} {len(wad)} bytes')
    if args.dry_run:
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
        for address, length in manifest['reservations']:
            write(cam, address, bytes(length), 'clear window')
        for address, data in images:
            write(cam, address, data, 'segment')
        write(cam, WAD_END - FOOTER, bytes(FOOTER), 'old WAD footer')
        if wad:
            write(cam, WAD_BASE, wad, 'WAD')
        write(cam, WAD_END - FOOTER, footer, 'WAD footer')
        read(cam, RAM_BASE, 0x2000)                     # as the reference loader does before the jump
        print(f'starting the image at 0x{manifest["entry"]:08x}')
        try:
            cam.cmd(bytes([0xCB]) + struct.pack('<III', U.ROM_FN, RAM_BASE, manifest['entry']) + b'\xff' * 3, 16, timeout=3000)
        except (U.UsbError, U.ReplyError) as exc:
            print(f'  the loader stopped answering ({exc}), which is expected: the image has taken over USB')
    except U.Error as exc:
        cam.release()
        sys.exit(f'STOPPED before the image was started: {exc}\nthe camera returns to its firmware by itself')
    cam.release()
    if not watch_sdk(cam, int(os.environ.get("DOOMLAUNCH_WATCH", "25"))):
        print('the image did not answer over USB in 25 s; look at the screen')
    print('Look at the screen. To return to the stock firmware: hold POWER 3 s, or unplug and power-cycle.')


if __name__ == '__main__':
    main()
