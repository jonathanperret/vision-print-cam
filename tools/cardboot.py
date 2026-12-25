#!/usr/bin/env python3
"""A card the camera's BootROM can start one of our programs from, and which stock still reads. Nothing here touches the flash.

    python3 tools/cardboot.py build PROGRAM.elf OUT.boot                 what goes on the card (no card is touched)
    python3 tools/cardboot.py write OUT.boot --camera --who "SESSION" --backup FILE [--dry-run]
    python3 tools/cardboot.py restore FILE --camera --who "SESSION" [--dry-run]
    sudo python3 tools/cardboot.py write|restore ... --disk /dev/diskN     the card in a reader

`--camera` is the camera's own card while the camera is a disk, through the broker (tools/camusb.py).

Only sectors before the card's first partition are written: sector 0 keeps the card's own partition table and gets our header above it,
and sectors 1.. get the stock bootstrap and the program. Files are not touched. `write` first saves every sector it will change to
FILE (and FILE.json); `restore` puts them back. A card without a partition table, with too little room before its first partition, or
already made this way is refused. So is any disk that is not removable, is 64 GB or more, or holds the system."""
import argparse, hashlib, json, os, plistlib, struct, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(Path(__file__).resolve().parent))
SECTOR = 512
TABLE = 0x1b8                               # disk signature, four partition entries, 55 AA: the card's own
LIMIT = 64 * 10 ** 9


class Failed(Exception):
    pass


def refuse_name(path):
    if Path(path).name.rstrip('. ').casefold() == 'destbin.bin':
        raise Failed('no file of that name: in a card\'s root it makes the stock firmware erase the flash')


def is_boot(sector):
    return sector[2:8] == b'\x02\x00BLDR' and sector[510:512] == b'\x55\xaa'


def check_boot(boot):
    if len(boot) % SECTOR or len(boot) <= 17 * SECTOR or not is_boot(boot[:SECTOR]) or any(boot[TABLE:510]):
        raise Failed('not made by `cardboot.py build`')
    if struct.unpack_from('<I', boot, 0x28)[0] + 0x11 != len(boot) // SECTOR:
        raise Failed('its header does not have its length')


def build(program, out):
    refuse_name(out)
    with tempfile.TemporaryDirectory() as folder:
        image = Path(folder) / 'flash.bin'
        subprocess.run([sys.executable, str(ROOT / 'emu/tools/mkcoldboot.py'), str(program), str(image)], check=True,
                       stdout=subprocess.DEVNULL)
        data = image.read_bytes()
    count = struct.unpack_from('<I', data, 0x28)[0]
    boot = data[:(0x11 + count) * SECTOR]   # header, bootstrap (sectors 1..16), program from sector 17
    check_boot(boot)
    Path(out).write_bytes(boot)
    print(f'{out}: {len(boot) // SECTOR} sectors, sha256 {hashlib.sha256(boot).hexdigest()[:16]}')


def combined(boot, old):
    """The sectors to write: ours, with the card's own disk signature and partition table in sector 0."""
    if old[510:512] != b'\x55\xaa':
        raise Failed('the card has no partition table (sector 0 does not end in 55 AA)')
    if is_boot(old):
        raise Failed('the card is already made this way: `restore` it first')
    if old[0] in (0xeb, 0xe9):
        raise Failed('the card is formatted without a partition table (sector 0 is the file system\'s own)')
    entries = [struct.unpack_from('<B3xB3xII', old, 0x1be + 16 * i) for i in range(4)]
    used = [(kind, start) for _, kind, start, size in entries if kind or size]
    if not used:
        raise Failed('the card\'s partition table is empty')
    if any(kind == 0xee for kind, _ in used):
        raise Failed('a GPT card: it keeps its partition table where the program would go')
    first = min(start for _, start in used)
    need = len(boot) // SECTOR
    if first < need:
        raise Failed(f'{need} sectors are needed before the first partition, which starts at sector {first}')
    return boot[:TABLE] + old[TABLE:SECTOR] + boot[SECTOR:]


class MacDisk:
    """A disk of the Mac's, by its raw device."""
    def __init__(self, name, dry):
        def plist(*what):
            done = subprocess.run(['diskutil', *what], capture_output=True, timeout=60)
            if done.returncode:
                raise Failed(f'diskutil {" ".join(what)} failed')
            return plistlib.loads(done.stdout)
        name = name.removeprefix('/dev/').removeprefix('r')
        about, system = plist('info', '-plist', name), plist('info', '-plist', '/')
        self.size = about.get('TotalSize') or about.get('Size') or 0
        self.name = f'/dev/{name}: "{about.get("MediaName", "?")}", {about.get("BusProtocol", "?")}, {self.size / 1e9:.3f} GB'
        systems = [system.get('ParentWholeDisk', '')]
        systems += [s.get('APFSPhysicalStore', '') for s in system.get('APFSPhysicalStores', [])]
        image = os.environ.get('CARDBOOT_ALLOW_IMAGE') and about.get('VirtualOrPhysical') == 'Virtual'    # the script's own test
        if not about.get('WholeDisk'):
            raise Failed(f'{self.name}: not a whole disk (name the disk, not a partition)')
        if any(s == name or s.startswith(name + 's') for s in systems):
            raise Failed(f'{self.name}: the system\'s own disk')
        if about.get('VirtualOrPhysical') == 'Virtual' and not image:
            raise Failed(f'{self.name}: a virtual disk')
        if about.get('Internal', True) and not about.get('RemovableMedia') and not image:
            raise Failed(f'{self.name}: an internal disk that cannot be removed')
        if not 0 < self.size < LIMIT:
            raise Failed(f'{self.name}: 64 GB or more, or of no size')
        self.sectors = self.size // SECTOR
        self.disk, self.dry, self.fd = name, dry, None

    def open(self):
        if not self.dry:
            done = subprocess.run(['diskutil', 'unmountDisk', self.disk], capture_output=True, text=True, timeout=60)
            if done.returncode:
                raise Failed(f'not unmounted: {(done.stdout + done.stderr).strip()}')
        try:
            self.fd = os.open(f'/dev/r{self.disk}', os.O_RDONLY if self.dry else os.O_RDWR)
        except PermissionError:
            raise Failed(f'no access to /dev/r{self.disk}: run with sudo') from None

    def read(self, first, count):
        data = os.pread(self.fd, count * SECTOR, first * SECTOR)
        if len(data) != count * SECTOR:
            raise Failed(f'short read at sector {first}')
        return data

    def write(self, first, data):
        if os.pwrite(self.fd, data, first * SECTOR) != len(data):
            raise Failed(f'short write at sector {first}')


class ScsiDisk:
    """The camera's card while the camera is a disk (stock, or a program of ours that offers it), through the broker."""
    STEP = 64

    def __init__(self, who, cam=None):
        import camusb
        if cam is None:
            import camclaim
            import ramlaunch
            if not who:
                raise Failed('say which session this is: --who "SESSION" (see camclaim.py)')
            other = camclaim.take(who, 'writing the card for the start from it')
            if other:
                raise Failed(f'the camera is taken by {camclaim.text(other)}\nnothing was changed')
            ramlaunch.unmount_disk()
            cam = camusb.Cam()
        self.cam = cam
        try:
            if cam.select('stock'):
                cam.stock_session()
            elif cam.select('loader'):
                cam.claim()
                if cam.inquiry() != camusb.DISK_IDENT:
                    cam.release()
                    raise Failed('the camera is in its loader, or runs a program that does not offer the card')
            else:
                raise Failed('no camera that is a disk on the bus (stock needs the card in to be one)')
            last, block = struct.unpack('>II', cam.cmd(b'\x25' + bytes(9), 8))
        except camusb.Error as exc:
            raise Failed(str(exc)) from None
        if block != SECTOR:
            raise Failed(f'sectors of {block} bytes')
        self.sectors, self.size = last + 1, (last + 1) * SECTOR
        self.name = f'the card in the camera, {self.size / 1e9:.3f} GB'
        if self.size >= LIMIT:
            raise Failed(f'{self.name}: 64 GB or more')

    def open(self):
        pass

    def read(self, first, count):
        pieces = []
        for at in range(first, first + count, self.STEP):
            n = min(self.STEP, first + count - at)
            pieces.append(self.cam.cmd(struct.pack('>BBIBHB', 0x28, 0, at, 0, n, 0), n * SECTOR, timeout=10000))
        return b''.join(pieces)

    def write(self, first, data):
        for off in range(0, len(data), self.STEP * SECTOR):
            piece = data[off:off + self.STEP * SECTOR]
            cdb = struct.pack('>BBIBHB', 0x2a, 0, first + off // SECTOR, 0, len(piece) // SECTOR, 0)
            self.cam.cmd_out(cdb, piece, timeout=10000)


def give_back(path):
    """A file made under sudo belongs to whoever ran sudo."""
    if os.environ.get('SUDO_UID'):
        os.chown(path, int(os.environ['SUDO_UID']), int(os.environ.get('SUDO_GID', -1)))


def write(disk, boot, backup, dry):
    check_boot(boot)
    refuse_name(backup)
    disk.open()
    count = len(boot) // SECTOR
    old = disk.read(0, count)
    new = combined(boot, old[:SECTOR])
    print(f'{disk.name}\n  sectors 0 to {count - 1} ({len(new)} bytes) before the first partition; the files are not touched')
    used = sum(old[i:i + SECTOR] != bytes(SECTOR) for i in range(SECTOR, len(old), SECTOR))
    print(f'  {used} of the sectors after sector 0 hold something now; all {count} are saved to {backup}')
    if dry:
        print('dry run: nothing written')
        return
    backup, about = Path(backup), Path(f'{backup}.json')
    if backup.exists() or about.exists():
        raise Failed(f'{backup} exists: give another name (the first save of a card is the one that counts)')
    backup.write_bytes(old)
    about.write_text(json.dumps({'sectors': count, 'disk_sectors': disk.sectors, 'sha256': hashlib.sha256(old).hexdigest()}) + '\n')
    for path in (backup, about):
        give_back(path)
    os.sync()
    disk.write(1, new[SECTOR:])             # sector 0 last: until then the card is as before to everyone
    disk.write(0, new[:SECTOR])
    if disk.read(0, count) != new:
        raise Failed(f'what was read back differs: put the card back with `restore {backup}`')
    print('written and read back')


def restore(disk, backup, dry):
    about = json.loads(Path(f'{backup}.json').read_text())
    old = Path(backup).read_bytes()
    count = about['sectors']
    if len(old) != count * SECTOR or hashlib.sha256(old).hexdigest() != about['sha256']:
        raise Failed(f'{backup} is not what was saved')
    if disk.sectors != about['disk_sectors']:
        raise Failed(f'{disk.name}: not the card that was saved (another size)')
    disk.open()
    now = disk.read(0, count)
    if now[TABLE:SECTOR] != old[TABLE:SECTOR]:
        raise Failed('the card\'s partition table is not the saved one: another card, or formatted since. Nothing written')
    print(f'{disk.name}\n  sectors 0 to {count - 1} get back what they held')
    if dry:
        print('dry run: nothing written')
        return
    disk.write(0, old[:SECTOR])             # sector 0 first: the header goes before the program does
    disk.write(1, old[SECTOR:])
    if disk.read(0, count) != old:
        raise Failed('what was read back differs: run it again')
    print('restored and read back')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    what = parser.add_subparsers(dest='what', required=True)
    p = what.add_parser('build')
    p.add_argument('program')
    p.add_argument('out')
    for name, arg in (('write', 'boot'), ('restore', 'backup')):
        p = what.add_parser(name)
        p.add_argument(arg)
        to = p.add_mutually_exclusive_group(required=True)
        to.add_argument('--disk')
        to.add_argument('--camera', action='store_true')
        p.add_argument('--who', default='', help='with --camera: the session, or "owner"')
        p.add_argument('--dry-run', action='store_true', help='read and check, write nothing')
        if name == 'write':
            p.add_argument('--backup', required=True, help='where the sectors are saved; not on the card')
    args = parser.parse_args(argv)
    try:
        if args.what == 'build':
            return build(args.program, args.out)
        disk = MacDisk(args.disk, args.dry_run) if args.disk else ScsiDisk(args.who)
        if args.what == 'write':
            write(disk, Path(args.boot).read_bytes(), args.backup, args.dry_run)
        else:
            restore(disk, args.backup, args.dry_run)
    except (Failed, OSError) as exc:
        sys.exit(f'{exc}')
    except Exception as exc:
        if type(exc).__module__ != 'camusb':
            raise
        sys.exit(f'USB: {exc}\nrun the same command again; after a `write` that had saved its backup, `restore` it first')
    finally:
        if args.what != 'build' and args.camera:
            print(f'when done with the camera: python3 tools/camclaim.py done "{args.who}"')


if __name__ == '__main__':
    main()
