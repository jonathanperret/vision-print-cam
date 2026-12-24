#!/usr/bin/env python3
"""Does anything still write to the camera's RAM once it is in the BootROM loader? Upload, then read back again and again and say
what changed. Nothing is started and nothing goes to the flash or the card; the loader restarts the camera a few seconds after.

    .venv/bin/python tools/ramwatch.py [--who SESSION] [--seconds 10] --fill 02000000 02180000     a pattern, to see any write
    .venv/bin/python tools/ramwatch.py [--who SESSION] [--seconds 10] DIR/build/NAME.elf          a program's own bytes

Start with the camera in its stock firmware (that is the case in question; a running image of ours is sent to the loader as
ramlaunch.py does, which shows the other case). Needs the USB broker. Every change goes to --out (ramwatch.txt): when it was first
seen, where, what was sent and what is there. A range that changes again after being written back is being written over and over.
"""
import argparse, os, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import camclaim
import camusb as U
import program_file
import ramlaunch

GAP = 64          # changed bytes closer than this are one range


def ranges(sent, got):
    """[start, end) offsets where they differ."""
    found = []
    for at in range(0, len(sent), 256):
        if sent[at:at + 256] == got[at:at + 256]:
            continue
        for i in range(at, min(at + 256, len(sent))):
            if sent[i] != got[i]:
                if found and i - found[-1][1] < GAP:
                    found[-1][1] = i + 1
                else:
                    found.append([i, i + 1])
    return found


def pattern(address, length):
    """Every word its own address, inverted: a zero, a constant or a copy from elsewhere all show, and a copy says from where."""
    assert address % 4 == 0 and length % 4 == 0
    return b''.join((~a & 0xffffffff).to_bytes(4, 'little') for a in range(address, address + length, 4))


def watch(cam, pieces, seconds, out, restore):
    """`pieces`: (address, bytes) already sent. Returns the number of changes seen."""
    expected = [bytearray(contents) for _, contents in pieces]
    start, count, passes = time.monotonic(), 0, 0
    with open(out, 'w') as log:
        def say(text):
            print(text, flush=True)
            print(text, file=log, flush=True)
        while True:
            for (address, contents), known in zip(pieces, expected):
                got = ramlaunch.read(cam, address, len(known))
                now = time.monotonic() - start
                for a, b in ranges(known, got):
                    count += 1
                    say(f'{now:7.2f} s  0x{address + a:08x} + {b - a}  was {bytes(known[a:a + 16]).hex()}  is {got[a:a + 16].hex()}')
                    if b - a > 16:
                        print(f'           sent {bytes(known[a:b][:256]).hex()}\n           got  {got[a:b][:256].hex()}', file=log)
                    if restore:
                        block = a & ~511
                        data = contents[block:(b + 511) & ~511]
                        for off in range(0, len(data), ramlaunch.WRITE_CHUNK):
                            cam.cmd_out(bytes([0xCB]) + ramlaunch.struct.pack('<III', U.ROM_FN, address + block + off, 0xFFFFFFFF) + b'\xff' * 3,
                                        data[off:off + ramlaunch.WRITE_CHUNK])
                        known[block:block + len(data)] = data
                    else:
                        known[a:b] = got[a:b]          # told once; a further change is told again
            passes += 1
            if time.monotonic() - start >= seconds:
                break
        say(f'{count} change(s) seen in {passes} pass(es) over {sum(len(c) for _, c in pieces)} bytes, {time.monotonic() - start:.1f} s')
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('program', nargs='?', type=Path, help='NAME.elf')
    parser.add_argument('--fill', nargs=2, metavar=('FROM', 'TO'), help='send a pattern over this range instead (hex)')
    parser.add_argument('--seconds', type=float, default=10.0, help='how long to go on reading (10)')
    parser.add_argument('--restore', action='store_true', help='write back what changed, to see whether it is written over again')
    parser.add_argument('--out', default='ramwatch.txt')
    parser.add_argument('--who', default='', help='the name of the session, or "owner"')
    args = parser.parse_args()
    if bool(args.program) == bool(args.fill):
        parser.error('a program, or --fill FROM TO')
    if args.fill:
        low, high = (int(a, 16) & ~3 for a in args.fill)
        if not U_RAM[0] <= low < high <= U_RAM[1]:
            parser.error(f'inside the RAM, {U_RAM[0]:08x}..{U_RAM[1]:08x}')
        pieces = [(low, pattern(low, high - low))]
    else:
        pieces = [(address, contents.ljust(memory, b'\0')) for address, contents, memory in program_file.load(args.program.resolve())[3]]
    if not args.who and os.environ.get('CLAUDECODE'):
        sys.exit('say which session: --who "SESSION" (see camclaim.py)')
    other = camclaim.take(args.who or 'owner', 'watching the RAM in the loader (ramwatch.py)')
    if other:
        sys.exit(f'the camera is taken by {camclaim.text(other)}\nnothing was changed on the camera')
    cam = U.Cam()
    try:
        if ramlaunch.from_running_image(cam) or ramlaunch.from_disk_by_scsi(cam):
            print('NOTE: this came from a running image, not from the stock firmware')
        elif '1908:3319' in cam.seen():
            print('NOTE: the loader was already there')
            cam.wait_loader(U.reference_rom(), 8)
        else:
            cam.stock_session()
            cam.enter_loader(U.reference_rom())
        # sent without ramlaunch.write's own check, which would stop at the first difference
        for address, contents in pieces:
            started = time.monotonic()
            for off in range(0, len(contents), ramlaunch.WRITE_CHUNK):
                cam.cmd_out(bytes([0xCB]) + ramlaunch.struct.pack('<III', U.ROM_FN, address + off, 0xFFFFFFFF) + b'\xff' * 3,
                            contents[off:off + ramlaunch.WRITE_CHUNK])
            print(f'sent 0x{address:08x} + {len(contents)} bytes ({time.monotonic() - started:.1f} s)', flush=True)
        watch(cam, pieces, args.seconds, args.out, args.restore)
        print(f'written to {args.out}. The camera returns to its firmware by itself.')
    except U.Error as exc:
        sys.exit(f'{exc}')
    finally:
        cam.release()


U_RAM = (program_file.RAM_BASE, program_file.RAM_END)

if __name__ == '__main__':
    main()
