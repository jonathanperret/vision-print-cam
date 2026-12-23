#!/usr/bin/env python3
"""Reach the BootROM loader with no memory card, through the endpoint that VPCCameraEndpoint.kext makes macOS declare.

    .venv/bin/python tools/macos-cardless/enter.py            look only: is endpoint 1 declared, does the camera answer INQUIRY on it
    .venv/bin/python tools/macos-cardless/enter.py --loader   then send 0xDA: the screen goes black and the loader appears

No root needed for this step (interface 4 has no macOS driver). RAM only: nothing is written to the flash or a card. Talking to the loader
afterwards needs the broker (tools/camusb.py) as usual, and the loader resets itself a few seconds after the last USB traffic, so
chain the next step: enter.py --loader && ramlaunch.py ...
"""
import argparse, os, struct, sys, time

VID, WEBCAM, LOADER = 0x1908, 0x3282, 0x3319
INTERFACE, OUT, IN = 4, 0x01, 0x81
LIBUSB = os.environ.get('KDC_LIBUSB', '/opt/homebrew/lib/libusb-1.0.dylib')


def command_block(cdb, length=0, inbound=False, tag=1):
    return struct.pack('<4sIIBBB', b'USBC', tag, length, 0x80 if inbound else 0, 0, len(cdb)) + bytes(cdb).ljust(16, b'\0')


assert len(command_block([0xDA])) == 31


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--loader', action='store_true', help='send 0xDA (enter the BootROM loader)')
    args = parser.parse_args()
    import usb.backend.libusb1, usb.core, usb.util
    backend = usb.backend.libusb1.get_backend(find_library=lambda _: LIBUSB if os.path.exists(LIBUSB) else None) or usb.backend.libusb1.get_backend()
    find = lambda pid: usb.core.find(idVendor=VID, idProduct=pid, backend=backend)
    device = find(WEBCAM)
    if device is None:
        sys.exit('no camera in webcam mode (1908:3282) on USB')
    interface = usb.util.find_descriptor(device[0], bInterfaceNumber=INTERFACE)
    if interface is None:
        sys.exit('macOS does not list interface 4: the kext is not loaded, or did not act (see README.md, "If it does not work")')
    print('endpoint 1 is declared')
    usb.util.claim_interface(device, INTERFACE)
    try:
        device.write(OUT, command_block([0x12, 0, 0, 0, 36, 0], 36, inbound=True), timeout=1500)
        reply = bytes(device.read(IN, 512, timeout=1500))
        status = bytes(device.read(IN, 512, timeout=1500))
        print(f'INQUIRY: {reply[8:36]!r}, status {status[:4]!r} {status[12:13].hex()}')
        if status[:4] != b'USBS':
            sys.exit('unexpected status block: stopping')
        if not args.loader:
            print('the camera answers drive commands with no card. Add --loader to enter the loader.')
            return
        print('sending 0xDA')
        device.write(OUT, command_block([0xDA] + [0xFF] * 15, tag=2), timeout=1500)
    finally:
        try:
            usb.util.release_interface(device, INTERFACE)
        except usb.core.USBError:
            pass
        usb.util.dispose_resources(device)
    end = time.monotonic() + 10
    while time.monotonic() < end:
        if find(LOADER) is not None:
            print('loader present (1908:3319)')
            return
        time.sleep(0.05)
    sys.exit('the loader did not appear within 10 s')


if __name__ == '__main__':
    main()
