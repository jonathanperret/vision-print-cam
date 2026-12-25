#!/usr/bin/env python3
"""Load a program into the camera's RAM over USB and start it. Nothing is written to the flash.

    .venv/bin/python tools/ramlaunch.py DIR/build/NAME.elf              load and start
    .venv/bin/python tools/ramlaunch.py DIR/build/NAME.elf --dry-run    check the file, print the plan, touch nothing

Only one session at a time has the camera (camclaim.py): this takes or renews the claim, and does nothing if another has it.
A Claude session gives its name and purpose: --who "SESSION" --what "WHAT FOR".

NAME.elf is the file the program's `make` produces, the same as for the memory card (format: program_file.py). Each of its pieces is sent
once, zeros included, and verified. Nothing else is written. A file for another camera is refused.

Needs the USB broker (sudo .venv/bin/python tools/camusb.py) and the camera on, with a card it accepts, plugged in; --dry-run needs
neither. An image that keeps the card as a USB disk is sent to the loader by a vendor request (no root, the disk mounted or not; the
disk is unmounted first so that macOS does not complain); --scsi uses the stock command 0xDA through the broker instead.
To get the stock firmware back afterwards: what the image offers (the SDK images power off when POWER is held 2 s;
`tools/apxd.py reboot`), otherwise unplug and power-cycle.
"""
import argparse, json, os, plistlib, struct, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camclaim
import camusb as U
import program_file

from program_file import BOARD, RAM_BASE, RAM_END
READ_CHUNK, WRITE_CHUNK = 0x1000, 0x200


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
                print('  the image answers: ' + json.dumps({k: info.get(k) for k in ('board', 'build_id', 'cpu_hz_estimate', 'previous_exception') if k in info}))
                return True
            finally:
                client.transport.close()
        except Exception as exc:
            if repr(exc) != note:
                note = repr(exc)
                print(f'  image not answering yet: {note}')
        time.sleep(0.5)
    return False


def unmount_disk():
    """Unmounts the camera's card if macOS has it: the disk is about to go."""
    def ask(*what):
        return plistlib.loads(subprocess.run(['diskutil', *what], capture_output=True, check=True, timeout=30).stdout)
    try:
        for disk in ask('list', '-plist', 'external', 'physical').get('WholeDisks', []):
            if 'Camera card' in ask('info', '-plist', disk).get('MediaName', ''):
                done = subprocess.run(['diskutil', 'unmountDisk', disk], capture_output=True, text=True, timeout=30)
                print(f'unmounting {disk}: {(done.stdout + done.stderr).strip()}')
    except (OSError, subprocess.SubprocessError, plistlib.InvalidFileException) as exc:
        print(f'the disk was not unmounted ({exc!r}); going on')


def from_disk_by_scsi(cam):
    """If the camera is our disk, send it to the loader with the stock command 0xDA, through the broker."""
    unmount_disk()
    try:
        if not cam.select('loader'):        # the disk has the loader's ids
            return False
        cam.claim()
        if cam.inquiry() != U.DISK_IDENT:
            cam.release()
            return False
    except U.Error:
        cam.release()
        return False
    print('a camera that is a disk is there; sending 0xDA')
    try:
        cam.cmd(bytes([0xDA]) + b'\xff' * 15)
    except U.UsbError as exc:
        print(f'  no status reply to 0xDA ({exc})')
    cam.release()
    cam.wait_loader(U.reference_rom())
    return True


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
        if isinstance(client.transport, apxd.DiskTransport):
            unmount_disk()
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
    parser.add_argument('program', type=Path, help='NAME.elf')
    parser.add_argument('--dry-run', action='store_true', help='check the file and print the plan; no USB')
    parser.add_argument('--scsi', action='store_true', help='leave a running disk image by the SCSI command 0xDA, not by a vendor request')
    parser.add_argument('--who', default='', help='the name of the session, or "owner"')
    parser.add_argument('--what', default='a test', help='what the camera is needed for')
    args = parser.parse_args()
    path = args.program.resolve()
    if not path.is_file():
        sys.exit(f'no file at {path}')
    _, build, entry, pieces = program_file.load(path)
    print(f'{path}\n  board {BOARD}, build {build}')
    pieces = [(address, contents.ljust(memory, b'\0')) for address, contents, memory in pieces]
    for address, contents in pieces:
        print(f'  0x{address:08x}..0x{address + len(contents):08x} {len(contents)} bytes')
    print(f'  entry 0x{entry:08x}. Nothing goes to the flash or the card.')
    if args.dry_run:
        print('dry run: no USB device and no socket is opened')
        return
    if not args.who and os.environ.get('CLAUDECODE'):
        sys.exit('say which session launches: --who "SESSION" --what "WHAT FOR" (see camclaim.py)')
    other = camclaim.take(args.who or 'owner', args.what)
    if other:
        sys.exit(f'the camera is taken by {camclaim.text(other)}\nnothing was changed on the camera')
    cam = U.Cam()
    try:
        if (not args.scsi and from_running_image(cam)) or from_disk_by_scsi(cam):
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
        for address, contents in pieces:
            write(cam, address, contents, 'piece')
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
    print('Look at the screen. To return to the stock firmware: hold POWER 2 s, or unplug and power-cycle.')


if __name__ == '__main__':
    main()
