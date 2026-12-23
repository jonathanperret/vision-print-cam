#!/usr/bin/env python3
"""Talk to a running SDK image (USB 1908:3319 "JT5295 SDK Debug") with the reference project's debug protocol. No root needed.

    .venv/bin/python tools/apxd.py info | logs | follow | keys [seconds] | irq | reboot

`follow` prints the log as it is written, until the image goes away or Ctrl-C; it also waits up to 60 s for the image to appear.
`keys` prints the key ladder's ADC value and the decoded key state whenever they change, to find which key is which.
`irq` reads the interrupt registers (test I1 in CAMERA-TESTS.md): 4804 routing, 4800 enables, 480c pending line, 18 CPU enables. Reads only,
and only registers the stock firmware or the SDK reads itself. The SDK never writes 4804, so it shows what the stock firmware or the reset left.
`reboot` asks the image to restart the camera, which brings the stock firmware back.
"""
import json, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'apxtool' / 'src'))
import usb.core, usb.backend.libusb1

_backend = usb.backend.libusb1.get_backend(find_library=lambda _: '/opt/homebrew/lib/libusb-1.0.dylib')
_find = usb.core.find
usb.core.find = lambda *a, **k: _find(*a, **{**k, 'backend': _backend})     # apxtool looks libusb up by name, which fails here
from apxtool.debug import DebugClient, USBTransport, Operation, Space


def client():
    return DebugClient(USBTransport(timeout_ms=2000))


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


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else 'info'
    if what == 'follow':
        return follow()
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
