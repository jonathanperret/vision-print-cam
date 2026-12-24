#!/usr/bin/env python3
"""Put files on the card of a camera that stays on the desk, plugged in. No root. macOS.

    .venv/bin/python tools/camput.py [--who SESSION] FILE... DIR

DIR is a folder of the card, /APPS or VIDEO say (made if missing; / is the root). The program on the camera (apx's `usblink`, and it
must offer its card: the camera application) is asked for the card, which becomes a disk this computer may write; the files are
copied without the `._` files macOS would add, the disk is mounted again and compared with the originals, then ejected, and the
program takes the card back. Refused while the camera films or prints. A file named DestBin.bin is never written to the root: the
stock firmware would program it over the flash at the next power-on (../re/stock-updater.md).
"""
import argparse, filecmp, os, plistlib, shutil, subprocess, sys, time
from pathlib import Path, PurePosixPath

sys.path.insert(0, str(Path(__file__).resolve().parent))
import camtest
from camtest import Failed

MEDIA = 'Camera card'                # the disk's name (INQUIRY): rust-sdk/apx/src/usb.rs


def destination(files, folder):
    """The files and the folder below the card's root, checked. Nothing is done to the camera before this."""
    parts = [p for p in folder.split('/') if p]      # by hand: pathlib keeps a leading //
    if any(p in ('.', '..') or '\\' in p for p in parts) or any(p.rstrip('. ') == '' for p in parts):
        raise Failed(f'not a folder of the card: {folder!r}')
    paths, names = [Path(f) for f in files], set()
    for path in paths:
        if not path.is_file():
            raise Failed(f'{path}: not a file')
        # FAT takes any case for the same name, and drops dots and spaces at the end
        name = path.name.rstrip('. ').casefold()
        if not parts and name == 'destbin.bin':
            raise Failed(f'{path}: refused. A DestBin.bin in the card\'s root makes the stock firmware erase the flash and program it')
        if name in names:
            raise Failed(f'{path.name}: two files of that name')
        names.add(name)
    if parts and parts[0].rstrip('. ').casefold() == 'destbin.bin' and len(parts) == 1:
        raise Failed('refused: a folder of that name in the root')
    return paths, PurePosixPath(*parts) if parts else PurePosixPath('.')


def diskutil(*what, check=True):
    done = subprocess.run(['diskutil', *what], capture_output=True, timeout=60)
    if check and done.returncode:
        raise Failed(f'diskutil {" ".join(what)}: {(done.stdout + done.stderr).decode(errors="replace").strip()}')
    return done.stdout


def info(disk):
    return plistlib.loads(diskutil('info', '-plist', disk))


def find_disk(media=MEDIA, which=('external', 'physical')):
    """(the whole disk, its volume) of the camera's card while this computer may write it, or None."""
    listed = plistlib.loads(diskutil('list', '-plist', *which))
    for entry in listed.get('AllDisksAndPartitions', []):
        try:
            whole = entry['DeviceIdentifier']
            about = info(whole)
            if media not in about.get('MediaName', '') or not about.get('WritableMedia'):
                continue
            volumes = [p['DeviceIdentifier'] for p in entry.get('Partitions', [])] or [whole]
            for volume in volumes:
                if info(volume).get('FilesystemType'):
                    return whole, volume
        except (Failed, KeyError, plistlib.InvalidFileException):
            pass                    # it went while we looked
    return None


def mounted(volume):
    """Where the volume is mounted, mounting it if need be."""
    where = info(volume).get('MountPoint')
    if not where:
        diskutil('mount', volume)
        where = info(volume).get('MountPoint')
    if not where:
        raise Failed(f'{volume} does not mount')
    return Path(where)


def tidy(folder, names):
    """Removes the ._ files macOS has put beside ours (it keeps a file's attributes so on FAT)."""
    for name in names:
        (folder / f'._{name}').unlink(missing_ok=True)


def copy(mount, paths, folder):
    target = mount / folder
    target.mkdir(parents=True, exist_ok=True)
    for path in paths:
        print(f'  {path.name}: {path.stat().st_size} bytes to /{folder / path.name}', flush=True)
        # the data only: no attributes, no resource forks
        with open(path, 'rb') as source, open(target / path.name, 'wb') as made:
            shutil.copyfileobj(source, made, 1 << 16)
            made.flush()
            os.fsync(made.fileno())
    tidy(target, [p.name for p in paths])


def compare(mount, paths, folder):
    for path in paths:
        if not filecmp.cmp(path, mount / folder / path.name, shallow=False):
            raise Failed(f'{path.name}: what the card gives back is not what was sent')


def transfer(whole, volume, paths, folder):
    """Copies, compares after mounting afresh (so that the card is read, not this computer's memory of it) and ejects."""
    ejected = False
    try:
        copy(mounted(volume), paths, folder)
        diskutil('unmountDisk', whole)
        mount = mounted(volume)
        compare(mount, paths, folder)
        tidy(mount / folder, [p.name for p in paths])
        diskutil('eject', whole)
        ejected = True
    finally:
        if not ejected:             # the program gets its card back even so
            diskutil('eject', whole, check=False)


def put(test, files, folder):
    """With a camtest.Test on the camera."""
    paths, folder = destination(files, folder)
    test.handover()
    print('  the card is with this computer', flush=True)
    end = time.monotonic() + 60
    while not (found := find_disk()):
        if time.monotonic() > end:
            raise Failed('no writable disk of the camera appeared (the program takes the card back by itself after 90 s)')
        time.sleep(0.5)
    transfer(*found, paths, folder)
    print(f'  {len(paths)} file(s) copied and compared; the card is ejected', flush=True)
    test.wait_card(camtest.PROGRAM, 30, 'the program has not taken the card back')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('files', nargs='+', help='files, then the folder of the card')
    parser.add_argument('--who', default='', help='the name of the session, or "owner" (the camera\'s claim)')
    args = parser.parse_args()
    if len(args.files) < 2:
        parser.error('FILE... DIR')
    camera = None
    try:
        destination(args.files[:-1], args.files[-1])           # before the camera is touched
        import camclaim
        if not args.who and os.environ.get('CLAUDECODE'):
            sys.exit('say which session: --who "SESSION" (see camclaim.py)')
        other = camclaim.take(args.who or 'owner', 'files to the card (camput.py)')
        if other:
            sys.exit(f'the camera is taken by {camclaim.text(other)}\nnothing was done to the camera')
        camera = camtest.Camera()
        put(camtest.Test(camera, Path('.'), args.who), args.files[:-1], args.files[-1])
    except Failed as exc:
        sys.exit(f'FAIL {exc}')
    finally:
        if camera:
            camera.close()
    print('PASS')


if __name__ == '__main__':
    main()
