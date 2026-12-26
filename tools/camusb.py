#!/usr/bin/env python3
"""USB access to the Vision Print Camera 211646, with or without root.

On macOS only root can take the camera's mass-storage interface from the system's disk driver. So that
the scripts that keep changing do not have to run as root, this file can run as a small broker:

    sudo .venv/bin/python tools/camusb.py        start the broker; leave it running, Ctrl-C to stop

The broker holds no knowledge of what is sent. It talks only to USB 0219:3280 (stock, card accepted) and
1908:3319 (BootROM loader), only on their mass-storage interface, and passes SCSI commands for whoever
connects to its socket (run/camusb.sock, readable and writable by the user who ran sudo, nobody else).
It does not judge the commands: anything the loader accepts, a client of the socket can send.

Scripts use `Cam()`, which talks to the broker when it is running and straight to USB when the script
itself runs as root. The device constants below come from device/kdc_dump.py of github.com/tbelbek/luxorparts-kdc030d-re.
"""
import hashlib, json, os, signal, socket, struct, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOCKET = ROOT / 'run' / 'camusb.sock'
LIBUSB = os.environ.get('KDC_LIBUSB', '/opt/homebrew/lib/libusb-1.0.dylib')
IDS = {'stock': (0x0219, 0x3280), 'loader': (0x1908, 0x3319)}
VENDORS = (0x0219, 0x1908)

ROM_FN, ROM_BASE = 0x00102620, 0x00100000         # the BootROM's 0xCB memory helper
HELPER = ((0x2530, 0x2584), (0x2620, 0x265C))     # the code 0xCB runs, checked before it is relied on
ROM_REF = ROOT / 'apxtool' / 'research' / 'jt5295-rom-00100000-64k.bin'
ROM_REF_SHA = 'f5b68ff45bff5f4f21c49008ed0a4bcbab01f2a2cb5aeff8f832ee41be460e39'
STOCK_DEV = bytes.fromhex('120110010000004019028032000101020001')
STOCK_CFG = bytes.fromhex('0902200001010080320904040002080650000705810200020107050102000201')
STOCK_SDK = '20160418V1.000'
DISK_IDENT = ('appotech', 'cameracard')            # INQUIRY of an image of ours that keeps the card as a disk, under the loader's ids
LOADER_INQUIRY = bytes.fromhex('008002022c0000004275696c6457696e566964656f3035304c6f616465722020312e3030')
LOADER_DEV = {bytes.fromhex('120100020000004008191933000101020001'), bytes.fromhex('120110010000004008191933000101020001')}
LOADER_CFG = {bytes.fromhex('0902200001010080300904000002080650000705810240000007050102400000'),
              bytes.fromhex('0902200001010080300904000002080650000705810200020007050102000200')}


class Error(Exception):
    """Anything that stops a session: a failed check, a refused request."""


class UsbError(Error):
    """The USB transfer itself failed (device gone, timeout, interface not available)."""


class ReplyError(Error):
    """The device answered, but not with a good status."""


ERRORS = {c.__name__: c for c in (Error, UsbError, ReplyError)}


# ---------------------------------------------------------------- the part that needs root

class Direct:
    """The seven operations, on libusb. Arguments and results are JSON values; bytes travel as hex."""
    OPS = ('seen', 'select', 'info', 'claim', 'cmd', 'cmd_out', 'release')

    def __init__(self):
        import usb.core, usb.util, usb.backend.libusb1
        self.usb = usb
        self.backend = usb.backend.libusb1.get_backend(find_library=lambda _: LIBUSB)
        if self.backend is None:
            raise Error(f'libusb not found at {LIBUSB}')
        self.dev = self.iface = None
        self.tag = 0x4B440000

    def call(self, op, **args):
        if op not in self.OPS:
            raise Error(f'unknown operation {op!r}')
        try:
            return getattr(self, '_' + op)(**args)
        except self.usb.core.USBError as exc:
            raise UsbError(str(exc)) from None
        except (TypeError, ValueError) as exc:
            raise Error(f'bad request for {op}: {exc}') from None

    def _seen(self):
        return sorted(f'{d.idVendor:04x}:{d.idProduct:04x}'
                      for d in self.usb.core.find(find_all=True, backend=self.backend) if d.idVendor in VENDORS)

    def _select(self, kind):
        self._release()
        vid, pid = IDS[kind] if kind in IDS else (None, None)
        if vid is None:
            raise Error(f'unknown device kind {kind!r}')
        found = list(self.usb.core.find(find_all=True, idVendor=vid, idProduct=pid, backend=self.backend))
        if len(found) > 1:
            raise Error('more than one camera connected')
        self.dev = found[0] if found else None
        return self.dev is not None

    def _need(self, claimed=False):
        if self.dev is None or (claimed and self.iface is None):
            raise Error('no device claimed' if claimed else 'no device selected')
        return self.dev

    def _info(self, strings=()):
        dev = self._need()
        device = bytes(dev.ctrl_transfer(0x80, 6, 0x0100, 0, 18))
        total = int.from_bytes(bytes(dev.ctrl_transfer(0x80, 6, 0x0200, 0, 9))[2:4], 'little')
        config = bytes(dev.ctrl_transfer(0x80, 6, 0x0200, 0, total))
        # Only the strings asked for: the BootROM loader stopped answering after a request for one it lacks.
        if not set(strings) <= {1, 2, 3}:
            raise ValueError('string index')
        texts = {str(index): self.usb.util.get_string(dev, index) for index in strings}
        return {'device': device.hex(), 'config': config.hex(), 'strings': texts}

    def _claim(self):
        dev, util = self._need(), self.usb.util
        try:
            intf = util.find_descriptor(dev.get_active_configuration(), bInterfaceClass=8)
            if intf is None or (intf.bInterfaceSubClass, intf.bInterfaceProtocol) != (6, 0x50):
                raise Error('no SCSI mass-storage interface')
            bulk = [e for e in intf if util.endpoint_type(e.bmAttributes) == util.ENDPOINT_TYPE_BULK]
            self.ep_in = next(e.bEndpointAddress for e in bulk if e.bEndpointAddress & 0x80)
            self.ep_out = next(e.bEndpointAddress for e in bulk if not e.bEndpointAddress & 0x80)
            if dev.is_kernel_driver_active(intf.bInterfaceNumber):
                dev.detach_kernel_driver(intf.bInterfaceNumber)
            util.claim_interface(dev, intf.bInterfaceNumber)
            self.iface = intf.bInterfaceNumber
        except Exception:
            util.dispose_resources(dev)
            raise
        return True

    def _cbw(self, cdb, length, flags, timeout):
        cdb = bytes.fromhex(cdb)
        if not 1 <= len(cdb) <= 16 or not 0 <= length <= 0x10000 or not 0 < timeout <= 60000:
            raise ValueError('command, length or timeout out of range')
        self.tag += 1
        cbw = struct.pack('<4sIIBBB16s', b'USBC', self.tag, length, flags, 0, len(cdb), cdb)
        if self.dev.write(self.ep_out, cbw, timeout=timeout) != 31:
            raise ReplyError('short command block')

    def _status(self, timeout):
        csw = bytes(self.dev.read(self.ep_in, 13, timeout=timeout))
        if len(csw) != 13 or struct.unpack('<4sIIB', csw) != (b'USBS', self.tag, 0, 0):
            raise ReplyError(f'bad status {csw.hex()}')

    def _cmd(self, cdb, length=0, timeout=1500):
        self._need(claimed=True)
        self._cbw(cdb, length, 0x80 if length else 0, timeout)
        data = bytes(self.dev.read(self.ep_in, length, timeout=timeout)) if length else b''
        self._status(timeout)
        if len(data) != length:
            raise ReplyError(f'short data {len(data)}/{length}')
        return data.hex()

    def _cmd_out(self, cdb, data, timeout=2000):
        self._need(claimed=True)
        data = bytes.fromhex(data)
        self._cbw(cdb, len(data), 0, timeout)
        if self.dev.write(self.ep_out, data, timeout=timeout) != len(data):
            raise ReplyError('short data out')
        self._status(timeout)
        return True

    def _release(self):
        if self.dev is not None:
            if self.iface is not None:
                try:
                    self.usb.util.release_interface(self.dev, self.iface)
                except self.usb.core.USBError:
                    pass
            self.usb.util.dispose_resources(self.dev)
        self.dev = self.iface = None
        return True


def serve(backend=None, path=None):
    """Serve one client at a time over a Unix socket; release the camera when a client goes away."""
    backend, path = backend or Direct(), path or SOCKET
    path.parent.mkdir(exist_ok=True)
    if path.exists():
        probe = socket.socket(socket.AF_UNIX)
        try:
            probe.connect(str(path))
            sys.exit(f'a broker is already running on {path}')
        except OSError:
            path.unlink()
        finally:
            probe.close()
    server = socket.socket(socket.AF_UNIX)
    mask = os.umask(0o177)
    server.bind(str(path))
    os.umask(mask)
    uid, gid = os.environ.get('SUDO_UID'), os.environ.get('SUDO_GID')
    if uid and gid:
        os.chown(path, int(uid), int(gid))
        os.chown(path.parent, int(uid), int(gid))
    server.listen(1)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    stamp = lambda: time.strftime('%H:%M:%S')
    if os.geteuid() != 0:
        print('warning: not running as root; macOS will refuse to hand over the camera')
    print(f'{stamp()} camera USB broker listening on {path}; Ctrl-C to stop', flush=True)
    try:
        while True:
            conn, _ = server.accept()
            print(f'{stamp()} client connected', flush=True)
            counts = {}
            with conn, conn.makefile('rwb') as stream:
                try:
                    for line in stream:
                        try:
                            request = json.loads(line)
                            op, args = request['op'], request.get('args', {})
                            reply = {'result': backend.call(op, **args)}
                            counts[op] = counts.get(op, 0) + 1
                            if op in ('select', 'claim'):
                                print(f'{stamp()} {op} {args.get("kind", "")}: {reply["result"]}', flush=True)
                        except Error as exc:
                            reply = {'error': type(exc).__name__, 'message': str(exc)}
                        except (KeyError, TypeError, ValueError) as exc:
                            reply = {'error': 'Error', 'message': f'bad request: {exc!r}'}
                        stream.write(json.dumps(reply).encode() + b'\n')
                        stream.flush()
                except OSError:
                    pass
            backend.call('release')
            print(f'{stamp()} client gone, camera released; operations: {counts}', flush=True)
    except KeyboardInterrupt:
        print()
    finally:
        backend.call('release')
        server.close()
        if path.exists():
            path.unlink()
        print(f'{stamp()} broker stopped')


# ---------------------------------------------------------------- the part scripts use, as any user

class Broker:
    """The same seven operations, through the broker's socket."""
    def __init__(self, path=None):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(str(path or SOCKET))
        self.stream = self.sock.makefile('rwb')

    def call(self, op, **args):
        self.stream.write(json.dumps({'op': op, 'args': args}).encode() + b'\n')
        self.stream.flush()
        line = self.stream.readline()
        if not line:
            raise UsbError('the broker closed the connection')
        reply = json.loads(line)
        if 'error' in reply:
            raise ERRORS.get(reply['error'], Error)(reply['message'])
        return reply['result']


def connect():
    try:
        return Broker()
    except OSError:
        pass
    try:        # in a worktree: the broker runs from the main folder
        git = subprocess.run(['git', '-C', ROOT, 'rev-parse', '--path-format=absolute', '--git-common-dir'], capture_output=True, text=True, check=True)
        return Broker(Path(git.stdout.strip()).parent / 'run' / 'camusb.sock')
    except (OSError, subprocess.SubprocessError):
        pass
    if os.geteuid() == 0:
        return Direct()
    sys.exit('The camera USB broker is not running. Start it in another terminal and leave it running:\n'
             f'    cd {ROOT} && sudo .venv/bin/python tools/camusb.py')


def norm(text):
    return ''.join(c for c in text.casefold() if c.isalnum())


def sha(data):
    return hashlib.sha256(data).hexdigest()


def reference_rom():
    ref = ROM_REF.read_bytes()
    if sha(ref) != ROM_REF_SHA:
        raise Error('the reference BootROM file is not the expected one')
    return ref


class Cam:
    def __init__(self, backend=None):
        self.b = backend or connect()

    def seen(self):
        return self.b.call('seen')

    def select(self, kind):
        return self.b.call('select', kind=kind)

    def info(self, strings=()):
        """(device descriptor, configuration descriptor, {index: string}) by standard requests."""
        got = self.b.call('info', strings=list(strings))
        return bytes.fromhex(got['device']), bytes.fromhex(got['config']), {int(k): v for k, v in got['strings'].items()}

    def claim(self):
        self.b.call('claim')

    def release(self):
        try:
            self.b.call('release')
        except Error:
            pass

    def cmd(self, cdb, length=0, timeout=1500):
        return bytes.fromhex(self.b.call('cmd', cdb=bytes(cdb).hex(), length=length, timeout=timeout))

    def cmd_out(self, cdb, data, timeout=2000):
        self.b.call('cmd_out', cdb=bytes(cdb).hex(), data=bytes(data).hex(), timeout=timeout)

    def inquiry_raw(self):
        return self.cmd(b'\x12\x00\x00\x00\x24\x00', 36)

    def inquiry(self):
        raw = self.inquiry_raw()
        return norm(raw[8:16].decode(errors='replace')), norm(raw[16:32].decode(errors='replace'))

    def rom_read(self, address, length):
        return self.cmd(bytes([0xCB]) + struct.pack('<III', ROM_FN, address, 0xFFFFFFFF) + b'\xff' * 3, length)

    def read_all(self, base, size, chunk=0x1000):
        return b''.join(self.rom_read(base + off, min(chunk, size - off)) for off in range(0, size, chunk))

    def sram_write(self, address, data):
        for off in range(0, len(data), 256):
            self.cmd_out(bytes([0xCB]) + struct.pack('<III', ROM_FN, address + off, 0xFFFFFFFF) + b'\xff' * 3,
                         data[off:off + 256])

    def launch(self, entry, param):
        return self.cmd(bytes([0xCB]) + struct.pack('<III', ROM_FN, param, entry) + b'\xff' * 3, 24, timeout=30000)

    def stock_session(self):
        """Find the camera in stock mode, check its descriptors, then take its interface."""
        if not self.select('stock'):
            raise Error(f'camera not found in stock USB mode with a card accepted (0219:3280); on the bus: {self.seen()}')
        device, config, strings = self.info([3])
        if (device, config, strings[3]) != (STOCK_DEV, STOCK_CFG, STOCK_SDK):
            self.release()
            raise Error('stock USB descriptors differ from the reference SDK build')
        self.claim()
        ident = self.inquiry()
        print(f'stock camera found, INQUIRY {ident}')
        if ident != ('buildwin', 'mediaplayer'):
            self.release()
            raise Error('not a Buildwin Media-Player')

    def enter_loader(self, ref, seconds=25):
        """From a stock session: 0xDA, wait for the BootROM loader, check it is the one we know."""
        print('sending 0xDA (reboot into the BootROM loader)')
        try:
            self.cmd(bytes([0xDA]) + b'\xff' * 15)
        except UsbError as exc:
            print(f'  no status reply to 0xDA ({exc}), which is expected')
        self.release()
        self.wait_loader(ref, seconds)

    def wait_loader(self, ref, seconds=25):
        """Wait for the BootROM loader to appear, take it, and check it is the one we know."""
        start, last_seen, last_error, ident = time.monotonic(), None, None, None
        while ident is None:
            now = time.monotonic() - start
            if now > seconds:
                raise Error(f'the loader did not become usable in {seconds} s')
            seen = self.seen()
            if seen != last_seen:
                print(f'  {now:6.2f}s on the bus: {seen or "no camera"}')
                last_seen = seen
            try:
                if self.select('loader'):
                    self.claim()
                    ident = self.inquiry()
                    if ident == DISK_IDENT:     # an image of ours that has not left the bus yet
                        ident = None
                        self.release()
                    else:
                        print(f'  {now:6.2f}s loader answered INQUIRY {ident}')
            except Error as exc:      # also 'no mass-storage interface': an image leaving has the loader's USB id
                if repr(exc) != last_error:
                    print(f'  {now:6.2f}s loader present but not usable yet: {exc!r}')
                    last_error = repr(exc)
                self.release()
            if ident is None:
                time.sleep(0.02)
        device, config, strings = self.info([1, 2])
        raw = self.inquiry_raw()
        print(f'loader: {strings[1]!r} {strings[2]!r}')
        if (ident != ('buildwin', 'video050loader') or raw != LOADER_INQUIRY or device not in LOADER_DEV
                or config not in LOADER_CFG or {strings[1], strings[2]} != {'BUILDWIN', 'BLDR v1.00'}):
            self.release()
            raise Error('loader fingerprint differs from the reference BootROMs; stopped before any memory command\n'
                        f'  ident {ident} inquiry {raw.hex()} device {device.hex()} config {config.hex()}')
        if self.rom_read(ROM_BASE, 16) != ref[:16]:
            self.release()
            raise Error('first 16 BootROM bytes differ from the JT5295 reference')
        for lo, hi in HELPER:
            if self.rom_read(ROM_BASE + lo, hi - lo) != ref[lo:hi]:
                self.release()
                raise Error(f'BootROM code at 0x{ROM_BASE + lo:x} differs from the reference')


if __name__ == '__main__':
    if len(sys.argv) > 1:
        sys.exit(__doc__)
    serve()
