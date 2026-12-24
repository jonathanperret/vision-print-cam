#!/usr/bin/env python3
"""Fetch the frame the running preview image keeps for the host, and write it as a PNG. No root needed.

    .venv/bin/python rust-sdk/preview-rs/fetch_frame.py out.png            over USB, from the running image (1908:3319 "JT5295 SDK Debug")
    python3 rust-sdk/preview-rs/fetch_frame.py out.png --memory FILE       from a file holding the 4 MiB of RAM from 0x02000000 (the emulator copy's
                                                               VPCEMU_DUMP=2000000:4194304:FILE); opens no USB device, imports no USB code
    ... --raw out.nv21                                         also write the 115200 raw bytes (320 x 240 Y, then interleaved V,U)

The image copies one complete frame aside (before it draws its text on it): frame 30 after every sensor start, and the next frame
whenever BACK is pressed. This script reads that copy with the debug link's ordinary memory reads, 4096 bytes at a time: the header
`preview_snapshot` (found by its symbol in build/preview-rs-linked.elf, which must be the build that is running: the build ids are compared),
then the pixels, then the header again to see that the copy did not change meanwhile. It changes nothing on the camera.

USB use is exactly that of tools/apxd.py (the same client from apxtool). The preview loses a few frames while it answers.
"""
import json, struct, subprocess, sys, zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ELF = HERE / 'build' / 'preview-rs-linked.elf'
PROGRAM = HERE / 'build' / 'previewr.elf'
NM = ROOT / 'appotech-sdk' / 'toolchain' / 'install' / 'bin' / 'or1k-appotech-elf-nm'
MAGIC = 0x53435056      # "VPCS"
RAM_BASE, RAM_SIZE = 0x02000000, 0x00400000


def symbol(name):
    for line in subprocess.run([str(NM), str(ELF)], capture_output=True, text=True, check=True).stdout.split('\n'):
        parts = line.split()
        if len(parts) == 3 and parts[2] == name: return int(parts[0], 16)
    sys.exit(f'{name} not found in {ELF}')


def usb_reader():
    sys.path.insert(0, str(ROOT / 'apxtool' / 'src'))
    import usb.core, usb.backend.libusb1
    backend = usb.backend.libusb1.get_backend(find_library=lambda _: '/opt/homebrew/lib/libusb-1.0.dylib')
    find = usb.core.find
    usb.core.find = lambda *a, **k: find(*a, **{**k, 'backend': backend})     # as tools/apxd.py: apxtool looks libusb up by name, which fails here
    from apxtool.debug import DebugClient, USBTransport
    client = DebugClient(USBTransport(timeout_ms=2000))
    info = client.info()
    sys.path.insert(0, str(ROOT / 'tools'))
    import program_file
    built = program_file.load(PROGRAM)[1]
    if info.get('build_id') != built:
        client.transport.close()
        sys.exit(f'the running image is build {info.get("build_id")}, {ELF} is build {built}: addresses would not match')
    return client.read, client.transport.close


def file_reader(path):
    data = Path(path).read_bytes()
    if len(data) != RAM_SIZE: sys.exit(f'{path} is not a {RAM_SIZE}-byte RAM dump')
    return (lambda address, length: data[address - RAM_BASE:address - RAM_BASE + length]), (lambda: None)


def png(path, width, height, rgb):
    def chunk(kind, body): return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    rows = b''.join(b'\0' + rgb[y * width * 3:(y + 1) * width * 3] for y in range(height))
    Path(path).write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows, 6)) + chunk(b'IEND', b''))


def nv21_to_rgb(data, width, height, pitch):
    """full-range BT.601, V first: the conversion the SDK's display path is documented with (display.h)"""
    clamp = lambda v: 0 if v < 0 else 255 if v > 255 else v
    out = bytearray(width * height * 3)
    for y in range(height):
        chroma = pitch * height + (y // 2) * pitch
        for x in range(width):
            Y = data[y * pitch + x]; V = data[chroma + (x & ~1)] - 128; U = data[chroma + (x | 1)] - 128
            i = (y * width + x) * 3
            out[i] = clamp(Y + ((359 * V) >> 8)); out[i + 1] = clamp(Y - ((88 * U + 183 * V) >> 8)); out[i + 2] = clamp(Y + ((454 * U) >> 8))
    return bytes(out)


def main():
    args = sys.argv[1:]
    def option(name):
        if name in args:
            i = args.index(name); value = args[i + 1]; del args[i:i + 2]; return value
    memory, raw = option('--memory'), option('--raw')
    if len(args) != 1 or args[0].startswith('-'): sys.exit(__doc__)
    out = args[0]
    header_address = symbol('preview_snapshot')
    read, close = file_reader(memory) if memory else usb_reader()
    try:
        for attempt in range(3):
            header = struct.unpack('<10I', read(header_address, 40))
            magic, sequence, sensor, frame, width, height, pitch, size, data_address, ticks = header
            if magic != MAGIC: sys.exit(f'no header at 0x{header_address:08x} (found {magic:08x}): is this the preview image?')
            if sequence == 0: sys.exit('the image has not kept a frame yet: it keeps frame 30 after a sensor start, and the next frame when BACK is pressed')
            if (width, height, pitch, size) != (320, 240, 320, 115200) or not RAM_BASE <= data_address <= RAM_BASE + RAM_SIZE - size:
                sys.exit(f'unexpected header {header}')
            if sequence & 1: continue                                  # a copy is being made right now
            data = read(data_address, size)
            if struct.unpack('<10I', read(header_address, 40))[1] == sequence: break
        else:
            sys.exit('the copy kept changing while it was read: try again')
    finally:
        close()
    if raw: Path(raw).write_bytes(data)
    png(out, width, height, nv21_to_rgb(data, width, height, pitch))
    luma = data[:pitch * height]
    print(f'{out}: sensor {sensor}, frame {frame} since its start, copy {sequence // 2}, mean luma {sum(luma) / len(luma):.1f} (min {min(luma)}, max {max(luma)})')


if __name__ == '__main__':
    main()
