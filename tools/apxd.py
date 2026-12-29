#!/usr/bin/env python3
"""Talk to a running SDK image (USB 1908:3319 "JT5295 SDK Debug") with the reference project's debug protocol. No root needed.
An image that keeps the card as a USB disk (apx's livedisk, product "JT5295 SDK Mass Storage") or is a webcam (product
"JT5295 SDK Camera") answers the same questions as vendor
requests on endpoint 0 (rust-sdk/apx/src/usblink.rs): info, logs, follow, read and reboot, with the disk mounted or not; no keys, no irq.

    .venv/bin/python tools/apxd.py info | logs | follow | keys [seconds] | irq | read ADDR LENGTH [FILE] | call ADDR|FILE [VALUE...] | reboot

`follow` prints the log as it is written, until the image goes away or Ctrl-C; it also waits up to 60 s for the image to appear.
`keys` prints the key ladder's ADC value and the decoded key state whenever they change, to find which key is which.
`irq` reads the interrupt registers (test I1 in CAMERA-TESTS.md): 4804 routing, 4800 enables, 480c pending line, 18 CPU enables. Reads only,
and only registers the stock firmware or the SDK reads itself. The SDK never writes 4804, so it shows what the stock firmware or the reset left.
`read` prints LENGTH bytes of memory at ADDR as 32-bit words (both in hex, multiples of 4), and writes them to FILE if given.
`call` runs a routine in the middle of the program and prints what it leaves in r11: the one at ADDR (hex), or the machine code in FILE, which is
sent along and must not depend on its address. Up to six VALUEs (hex) go to r3..r8. For programs built since 2026-12-25. A routine that does not
come back takes the program down, and most often the watchdog restarts the camera; not always.
`reboot` asks the image to restart the camera, which brings the stock firmware back.
"""
import json, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import usb.core, usb.util, usb.backend.libusb1

_backend = usb.backend.libusb1.get_backend(find_library=lambda _: '/opt/homebrew/lib/libusb-1.0.dylib')
_find = usb.core.find
usb.core.find = lambda *a, **k: _find(*a, **{**k, 'backend': _backend})     # apxtool looks libusb up by name, which fails here
from apxtool.debug import DebugClient, USBTransport, Operation, Space
from apxtool.errors import ApxError, TransferError


DISK_PRODUCT = 'JT5295 SDK Mass Storage'
CAMERA_PRODUCT = 'JT5295 SDK Camera'
# where there is no debug link: the camera as a disk (3318; 3319, the loader's, in builds with the C SDK), and as a webcam
CONTROL_LINKS = ((0x3318, DISK_PRODUCT), (0x3319, DISK_PRODUCT), (0x3317, CAMERA_PRODUCT), (0x3316, 'JT5295 SDK Camera and Disk'))
VENDOR_REQUEST = 0xa0


class DiskTransport:
    """The debug protocol over endpoint 0 of a camera that is a disk or a webcam. No interface is claimed, so macOS keeps them."""
    def __init__(self, device, timeout_ms=2000):
        self.device, self.timeout_ms = device, timeout_ms

    @classmethod
    def find(cls):
        for product_id, product in CONTROL_LINKS:
            for device in usb.core.find(find_all=True, idVendor=0x1908, idProduct=product_id):
                try:        # the BootROM loader has the disk's ids: its product string is another one
                    if device.product == product:
                        return cls(device)
                except (usb.core.USBError, ValueError):
                    pass
        return None

    def exchange(self, data):
        try:
            if self.device.ctrl_transfer(0x40, VENDOR_REQUEST, 0, 0, data, self.timeout_ms) != len(data):
                raise TransferError('short USB write')
            return bytes(self.device.ctrl_transfer(0xc0, VENDOR_REQUEST, 0, 0, 24 + 4096, self.timeout_ms))
        except OSError as exc:
            raise TransferError(f'USB transfer failed: {exc}') from exc

    def close(self):
        usb.util.dispose_resources(self.device)


def client():
    try:
        return DebugClient(USBTransport(timeout_ms=2000))
    except ApxError:
        disk = DiskTransport.find()
        if disk is None:
            raise
        return DebugClient(disk)


def irq(c):
    """Test I1. Returns the lines to print."""
    read = lambda a: int.from_bytes(c.read(a, 4, space=Space.SPR, width=4), 'little')
    route, enabled, pending, cpu = (read(a) for a in (0x4804, 0x4800, 0x480c, 0x18))
    lines = lambda v: ', '.join(str(n) for n in range(32) if v >> n & 1) or 'none'
    return [f'4804 = {route:08x}   lines routed to vector 0x50: {lines(route)}',
            f'4800 = {enabled:08x}   lines enabled: {lines(enabled)}',
            f'480c = {pending:08x}   pending line for 0x50: {pending & 31}, for 0x80: {pending >> 16 & 31} (above 29: none)',
            f'0018 = {cpu:08x}   bit 1 (vector 0x50) {cpu >> 1 & 1}, bit 2 (vector 0x80) {cpu >> 2 & 1}']


def follow():
    c, until = None, time.monotonic() + 60
    while c is None:
        try:
            c = client()
        except Exception:
            if time.monotonic() > until:
                sys.exit('no running image found in 60 s')
            time.sleep(0.2)
    try:
        while True:
            text = c.logs()
            sys.stdout.write(text.decode(errors='replace')); sys.stdout.flush()
            if not text:
                time.sleep(0.05)
    except KeyboardInterrupt:
        pass
    except Exception as e:
        print(f'\n[{time.strftime("%H:%M:%S")}] the image stopped answering: {e!r}')
    finally:
        try: c.transport.close()
        except Exception: pass


def words(address, data):
    """Lines of four little-endian 32-bit words, each line with its address."""
    w = [int.from_bytes(data[i:i + 4], 'little') for i in range(0, len(data), 4)]
    return [f'{address + 4 * i:08x}: ' + ' '.join(f'{v:08x}' for v in w[i:i + 4]) for i in range(0, len(w), 4)]


CALL = 16


def call(c, routine, values=()):
    """Runs a routine on the camera; its r11. `routine`: an address, or bytes of machine code. `values`: r3 to r8."""
    values = [*values, *[0] * (6 - len(values))]
    if len(values) != 6:
        raise ValueError('six values at most')
    payload = b''.join((v & 0xffffffff).to_bytes(4, 'little') for v in values)
    carried = not isinstance(routine, int)
    if carried:
        payload += bytes(routine)
    return int.from_bytes(c.request(CALL, width=4, address=0 if carried else routine, length=len(payload), payload=payload), 'little')


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else 'info'
    if what == 'follow':
        return follow()
    if what == 'read':          # before opening the USB link: a mistake in the arguments must not touch the camera
        try:
            address, length = (int(a, 16) for a in sys.argv[2:4])
        except ValueError:
            sys.exit(__doc__)
        if address % 4 or length % 4 or not 0x02000000 <= address < address + length <= 0x02400000:
            sys.exit('read: multiples of 4, inside the RAM (2000000..2400000)')
    if what == 'call':
        try:
            routine = Path(sys.argv[2])
            routine = routine.read_bytes() if routine.is_file() else int(sys.argv[2], 16)
            values = [int(v, 16) for v in sys.argv[3:]]
        except (IndexError, ValueError):
            sys.exit(__doc__)
        if len(values) > 6 or (routine % 4 or not routine if isinstance(routine, int) else len(routine) % 4 or not 0 < len(routine) <= 4072):
            sys.exit('call: an address, or a file, in multiples of 4 (4072 bytes at most), and six values at most')
    c = client()
    try:
        if what == 'info':
            print(json.dumps(c.info(), indent=1))
        elif what == 'logs':
            print(c.logs().decode(errors='replace'))
        elif what == 'keys':
            until, last = time.monotonic() + float(sys.argv[2] if len(sys.argv) > 2 else 30), None
            while time.monotonic() < until:
                g = json.loads(c.request(Operation.GPIO))
                now = (g.get('adc'), g.get('state'), g.get('raw_state'))
                if last is None or abs((now[0] or 0) - (last[0] or 0)) > 12 or now[1:] != last[1:]:
                    print(f'{time.strftime("%H:%M:%S")} adc {now[0]} state {now[1]} raw {now[2]}', flush=True)
                    last = now
                time.sleep(0.03)
        elif what == 'irq':
            print('\n'.join(irq(c)))
        elif what == 'read':
            data = c.read(address, length, width=4)
            if len(sys.argv) > 4:
                Path(sys.argv[4]).write_bytes(data)
            print('\n'.join(words(address, data)))
        elif what == 'call':
            print(f'{call(c, routine, values):08x}')
        elif what == 'reboot':
            from apxtool.system import SystemClient
            SystemClient(c).reboot()
            print('reboot requested')
        else:
            sys.exit(__doc__)
    finally:
        c.transport.close()


if __name__ == '__main__':
    main()
