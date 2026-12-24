#!/usr/bin/env python3
"""Sets the alarm a minute ahead by the keys, waits for it to ring, takes a picture and stops it with SHUTTER. All by tools/camtest.py.

    .venv/bin/python rust-sdk/camera-app/tests/alarm.py --who SESSION
    .venv/bin/python rust-sdk/camera-app/tests/alarm.py --emulator rust-sdk/camera-app/build/camera.elf --emu "--sd CARD.img"

The camera application must be on its menu, just started, its first tile chosen, a card in, the clock set. The alarm is left off,
at the time of the test; its days are cleared. The ticket is printed if the settings ask for one and there is paper.
"""
import argparse, datetime, re, shlex, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'tools'))
import camtest

FIELDS = 10                                                 # hour, minute, on or off, seven days (src/horloge.rs)


def logged(test, pattern, seconds=10):
    """Waits for the line, then gives what the pattern caught."""
    test.step(['wait-log', pattern.split('(')[0], str(seconds)])
    start = test.found - len(pattern.split('(')[0])
    while not (match := re.compile(pattern + r'[^\n]*\n').search(test.text, start)):
        test.wait(0.2)
    return match.groups()


def turns(now, wanted, of):
    """The fewest presses from `now` to `wanted` on a wheel of `of` values: the key and how often."""
    up = (wanted - now) % of
    return ('UP', up) if up <= of - up else ('DOWN', of - up)


def run(test):
    step = lambda line: test.step(shlex.split(line))
    for _ in range(4):
        step('key DOWN')
    step('key SHUTTER')
    test.wait(1)
    test.poll()
    if 'camera: clock not set' in test.text:
        raise camtest.Failed('the clock is not set')
    stamp = logged(test, r'camera: clock (\d+-\d+-\d+ \d+:\d+:\d+)')[0]
    now = datetime.datetime.strptime(stamp, '%Y-%m-%d %H:%M:%S')
    step('key SHUTTER')
    hour, minute, on, days = map(int, logged(test, r'alarm: edit (\d+):(\d+) on=(\d) days=(\d+)'))
    # at least 45 s ahead once the keys are pressed
    at = (now + datetime.timedelta(seconds=105)).replace(second=0)
    wanted = [turns(hour, at.hour, 24), turns(minute, at.minute, 60)]
    changed = any(count for _, count in wanted)
    for field in range(FIELDS):
        if field < 2:
            key, count = wanted[field]
            for _ in range(count):
                step(f'key {key}')
        elif field == 2 and not (on or changed):
            step('key UP')                                  # (a turn of the time switches it on by itself)
        elif field > 2 and days >> (field - 3) & 1:
            step('key UP')
        step('key SHUTTER')
    step('key BACK')
    logged(test, f'alarm: next {at:%Y-%m-%d %H:%M}, chip set: true')
    logged(test, f'alarm: ringing at {at:%H:%M}', 180)
    step('sleep 2')
    step('shot ringing.png')
    step('key SHUTTER')
    logged(test, 'alarm: stopped, off')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--who', default='', help='the name of the session, or "owner"')
    parser.add_argument('--out', type=Path, default=Path('camtest-out'))
    parser.add_argument('--emulator', type=Path, metavar='NAME.elf')
    parser.add_argument('--emu', default='', help='more options for the emulator, in one string')
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    if args.emulator:
        camera = camtest.Emulator(args.emulator, shlex.split(args.emu), args.out)
    else:
        import camclaim
        args.who = args.who or 'owner'
        other = camclaim.take(args.who, 'the alarm test')
        if other:
            sys.exit(f'the camera is taken by {camclaim.text(other)}\nnothing was done to the camera')
        camera = camtest.Camera()
    test = camtest.Test(camera, args.out, args.who)
    failure = None
    try:
        run(test)
    except (camtest.Failed, ValueError) as exc:
        failure = str(exc)
    finally:
        camera.close()
        (args.out / 'camera.log').write_text(test.text)
    if failure:
        sys.exit(f'FAIL {failure}\n     log: {args.out / "camera.log"}')
    print(f'PASS (log and picture in {args.out})')


if __name__ == '__main__':
    main()
