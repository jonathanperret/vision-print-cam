#!/usr/bin/env python3
"""Talk to a running SDK image (USB 1908:3319 "JT5295 SDK Debug") with the reference project's debug protocol. No root needed.

    .venv/bin/python tools/apxd.py info | logs | keys [seconds] | reboot

`keys` prints the key ladder's ADC value and the decoded key state whenever they change, to find which key is which.
`reboot` asks the image to restart the camera, which brings the stock firmware back.
"""
import json, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'Action_Digital_Kids_Camera_DOOM' / 'tools' / 'python'))
import usb.core, usb.backend.libusb1

_backend = usb.backend.libusb1.get_backend(find_library=lambda _: '/opt/homebrew/lib/libusb-1.0.dylib')
_find = usb.core.find
usb.core.find = lambda *a, **k: _find(*a, **{**k, 'backend': _backend})     # apxtool looks libusb up by name, which fails here
from apxtool.debug import DebugClient, USBTransport, Operation


def client():
    return DebugClient(USBTransport(timeout_ms=2000))


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else 'info'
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
