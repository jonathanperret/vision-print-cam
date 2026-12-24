"""Runs one of the Python tools (tools/*.py) on the made-up camera of tests/fake, for the comparison in tests/session.rs. It opens no USB
and does not know the real broker's socket nor the real claim. Goes away with the Python tools.
    python shim.py CAMERA_SOCKET RUN_FOLDER PYTHON_LIBRARY TOOL [ARGUMENT ...]"""
import json, socket, sys
from pathlib import Path
from types import SimpleNamespace as Bag

camera, run, apxtool, tool = sys.argv[1], Path(sys.argv[2]), sys.argv[3], sys.argv[4]
root = Path(__file__).resolve().parents[4]
sys.path[:0] = [str(root / 'tools'), str(root / 'tools' / 'flash-reader'), apxtool]
import usb.backend, usb.backend.libusb1, usb.core

link = socket.socket(socket.AF_UNIX); link.connect(camera); stream = link.makefile('rwb')


def call(op, **args):
    stream.write(json.dumps([op, args]).encode() + b'\n'); stream.flush()
    reply = json.loads(stream.readline())
    if 'error' in reply:
        raise usb.core.USBError(reply['error'])
    return reply['ok']


def zeros(names, **known):
    return Bag(**{**dict.fromkeys(names.split(), 0), 'extra_descriptors': [], **known})


class Backend(usb.backend.IBackend):
    def enumerate_devices(self): return call('list')
    def get_parent(self, dev): return None
    def get_device_descriptor(self, dev):
        return zeros('bLength bDescriptorType bcdUSB bDeviceClass bDeviceSubClass bDeviceProtocol bMaxPacketSize0 bcdDevice iManufacturer '
                     'iSerialNumber address bus port_number speed', port_numbers=(1,), idVendor=dev['vid'], idProduct=dev['pid'],
                     iProduct=dev['product'], bNumConfigurations=1)
    def get_configuration_descriptor(self, dev, config):
        if config: raise IndexError
        return zeros('bLength bDescriptorType wTotalLength iConfiguration bmAttributes bMaxPower', bNumInterfaces=len(dev['interfaces']),
                     bConfigurationValue=1)
    def get_interface_descriptor(self, dev, intf, alt, config):
        if alt: raise IndexError
        i = dev['interfaces'][intf]
        return zeros('bLength bDescriptorType bAlternateSetting iInterface', bInterfaceNumber=i['number'], bNumEndpoints=len(i['endpoints']),
                     bInterfaceClass=i['class'][0], bInterfaceSubClass=i['class'][1], bInterfaceProtocol=i['class'][2])
    def get_endpoint_descriptor(self, dev, ep, intf, alt, config):
        address, attributes = dev['interfaces'][intf]['endpoints'][ep]
        return zeros('bLength bDescriptorType wMaxPacketSize bInterval bRefresh bSynchAddress', bEndpointAddress=address, bmAttributes=attributes)
    def open_device(self, dev): return call('open', generation=dev['generation'])
    def close_device(self, h): call('close', handle=h)
    def get_configuration(self, h): return call('configuration', handle=h)
    def claim_interface(self, h, i): call('claim', handle=h, interface=i)
    def release_interface(self, h, i): call('release', handle=h, interface=i)
    def is_kernel_driver_active(self, h, i): return call('kernel_driver_active', handle=h, interface=i)
    def detach_kernel_driver(self, h, i): call('detach_kernel_driver', handle=h, interface=i)
    def bulk_write(self, h, ep, intf, data, timeout): return call('bulk_out', handle=h, endpoint=ep, data=data.tobytes().hex(), timeout=timeout)
    def bulk_read(self, h, ep, intf, buff, timeout): return self.fill(buff, call('bulk_in', handle=h, endpoint=ep, length=len(buff), timeout=timeout))
    def ctrl_transfer(self, h, kind, request, value, index, data, timeout):
        args = dict(handle=h, kind=kind, request=request, value=value, index=index, timeout=timeout)
        if kind & 0x80:
            return self.fill(data, call('control_in', length=len(data), **args))
        return call('control_out', data=data.tobytes().hex(), **args)
    @staticmethod
    def fill(buff, text):
        data = bytes.fromhex(text)
        buff[:len(data)] = type(buff)('B', data)
        return len(data)


backend = Backend()
usb.backend.libusb1.get_backend = lambda find_library=None: backend
import camclaim, camusb
camusb.SOCKET = run / 'camusb.sock'
camusb.ROM_REF = root / 'dumps' / 'bootrom.bin'
camclaim.claim_file = lambda: run / 'camera-claim.json'
if tool == 'camusb':
    camusb.serve()
else:
    module = __import__(tool)
    module.unmount_disk = lambda: None
    sys.argv = [tool, *sys.argv[5:]]
    module.main()
