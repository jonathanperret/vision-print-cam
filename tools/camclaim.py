#!/usr/bin/env python3
"""Who is using the camera: one claim, shared by every session and worktree on this computer, so that no one launches over another's test.

    python3 tools/camclaim.py                                       who has it
    python3 tools/camclaim.py take "SESSION" "WHAT FOR" [MINUTES]   take or renew it (30 minutes if not said); exit 1 if another has it
    python3 tools/camclaim.py done "SESSION"                        give it back

SESSION is the name other sessions can write to. tools/ramlaunch.py takes the claim by itself (--who, --what) and refuses to launch over
another's. A claim ends by itself after its minutes. The file is run/camera-claim.json in the main folder, not in Git.
"""
import fcntl, json, subprocess, sys, time
from pathlib import Path


def claim_file():
    here = Path(__file__).resolve().parent
    common = subprocess.run(['git', '-C', here, 'rev-parse', '--path-format=absolute', '--git-common-dir'], capture_output=True, text=True, check=True).stdout.strip()
    path = Path(common).parent / 'run' / 'camera-claim.json'
    path.parent.mkdir(exist_ok=True)
    return path


def change(what):
    """what(claim or None) -> (new claim, None to end it, or the same; result), with the file locked."""
    with open(claim_file(), 'a+') as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        f.seek(0)
        try:
            old = json.loads(f.read())
        except ValueError:
            old = None
        if old and old['until'] < time.time():
            old = None
        new, result = what(old)
        f.seek(0); f.truncate()
        if new:
            f.write(json.dumps(new))
        return result


def text(claim):
    return f'{claim["who"]}, for: {claim["what"]}, until {time.strftime("%H:%M", time.localtime(claim["until"]))}'


def holder():
    return change(lambda old: (old, old))


def take(who, what, minutes=30):
    """None if it is ours now, otherwise the other's claim."""
    def f(old):
        if old and old['who'] != who:
            return old, old
        until = time.time() + 60 * minutes
        return {'who': who, 'what': what, 'until': max(until, old['until'] if old else 0)}, None
    return change(f)


def done(who):
    return change(lambda old: (old, False) if old and old['who'] != who else (None, True))


def main():
    a = sys.argv[1:]
    if not a:
        c = holder()
        print(f'taken by {text(c)}' if c else 'free')
    elif a[0] == 'take' and len(a) in (3, 4):
        other = take(a[1], a[2], float(a[3]) if len(a) == 4 else 30)
        if other:
            sys.exit(f'taken by {text(other)}')
        print(f'yours: {text(holder())}')
    elif a[0] == 'done' and len(a) == 2:
        if not done(a[1]):
            sys.exit(f'not yours: taken by {text(holder())}')
        print('free')
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
