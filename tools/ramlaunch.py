#!/usr/bin/env python3
"""Load any RAM image built for the Vision Print Camera 211646 over USB and start it. No WAD, nothing written to the flash.

    .venv/bin/python tools/ramlaunch.py sensorid/build/sensorid.manifest.json --dry-run   check the files, print the plan, touch nothing
    .venv/bin/python tools/ramlaunch.py sensorid/build/sensorid.manifest.json             load and start

The manifest is the one tools/manifest.py of the reference project writes next to the ELF (board "vision-211646").

This is tools/doomlaunch.py with the WAD left out: it calls doomlaunch's own functions (load_manifest for the checks, main for the
session), so the USB steps are exactly the ones that have started the DOOM image on this camera: enter the BootROM loader (from the
stock firmware, from a running image of ours, or already there), clear the RAM windows the manifest claims, write and verify its
segments, start it. doomlaunch also clears the 16-byte WAD footer at 0x0217fff0, in RAM that an image without a WAD does not use.

Needs the USB broker (sudo .venv/bin/python tools/camusb.py) and the camera on, with a card it accepts, plugged in; --dry-run needs
neither and opens no USB device and no socket. To get the stock firmware back afterwards: what the image offers (the SDK images power
off when POWER is held 3 s; `tools/apxd.py reboot`), otherwise unplug and power-cycle.
"""
import argparse, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import doomlaunch as D


def main():
    parser = argparse.ArgumentParser(description='RAM-launch a vision-211646 image without a WAD (see the top of this file)')
    parser.add_argument('manifest', type=Path)
    parser.add_argument('--dry-run', action='store_true', help='check the files and print the plan; no USB')
    args = parser.parse_args()
    path = args.manifest.resolve()
    if not path.is_file():
        sys.exit(f'no manifest at {path}')
    manifest, images = D.load_manifest(path)             # exits unless board, schema, hashes and windows are right
    print(f'{path}')
    print(f'  board {manifest["board"]}, build {manifest["build_id"]}, clock policy {manifest["clock_policy"]}, ELF sha256 {manifest["elf_sha256"][:16]}...')
    print('  RAM windows that will be zeroed: ' + ', '.join(f'0x{a:08x}+0x{n:x}' for a, n in manifest['reservations']))
    print(f'  then the segments below are written and verified, 16 zero bytes go to 0x{D.WAD_END - D.FOOTER:08x} (doomlaunch\'s WAD footer),')
    print(f'  and the BootROM loader is asked to jump to 0x{manifest["entry"]:08x}. No WAD. Nothing goes to the flash or the card.')
    if args.dry_run:
        print('dry run: no USB device and no socket is opened')
    sys.argv = [sys.argv[0], str(path), '--no-wad'] + (['--dry-run'] if args.dry_run else [])
    D.main()


if __name__ == '__main__':
    main()
