#!/usr/bin/env python3
"""The queue for the camera: who has it and who waits, shared by every session and worktree on this computer, so that no one launches over another's test.

    python3 tools/camqueue/camqueue.py                                       who has it
    python3 tools/camqueue/camqueue.py take "SESSION" "WHAT FOR" [MINUTES]   take or renew it (30 minutes if not said); exit 1 if another has it
    python3 tools/camqueue/camqueue.py done "SESSION"                        give it back; also ends its `ask`
    python3 tools/camqueue/camqueue.py wait "SESSION" "WHAT FOR" [MINUTES]   stand in the queue (`take` leaves it); again to change it, "" to leave
    python3 tools/camqueue/camqueue.py ask "SESSION" "STEP" ["STEP" ...]     what the owner has to do, one short step each; "" when it is done

The owner sees all this on a page, http://127.0.0.1:8212 (page.py, beside this file), which this tool starts if it is not running: whatever needs the
owner goes there with `ask`, as well as in the session's own chat, and is taken down as soon as it is done.

For agents that work on the camera at the same time. No other tool knows of it: take the camera before the first USB contact, and give it
back after. SESSION is the name other sessions can write to. A turn ends by itself after its minutes. The files are run/camera-claim.json and run/camera-board.json (queue and
requests) in the main folder, not in Git.
"""
import fcntl, json, socket, subprocess, sys, time
from pathlib import Path


def turn_file():
    here = Path(__file__).resolve().parent
    common = subprocess.run(['git', '-C', here, 'rev-parse', '--path-format=absolute', '--git-common-dir'], capture_output=True, text=True, check=True).stdout.strip()
    path = Path(common).parent / 'run' / 'camera-claim.json'      # its first name, kept: sessions in older checkouts read the same file
    path.parent.mkdir(exist_ok=True)
    return path


def change(what):
    """what(turn or None) -> (new turn, None to end it, or the same; result), with the file locked."""
    with open(turn_file(), 'a+') as f:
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


def board(what=None):
    """The queue and the requests to the owner: {'queue': [{who, what, minutes, since}], 'asks': [{who, steps, since}]}, changed by what(board)."""
    with open(turn_file().with_name('camera-board.json'), 'a+') as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        f.seek(0)
        try:
            b = json.loads(f.read())
        except ValueError:
            b = {'queue': [], 'asks': []}
        if what:
            what(b)
            f.seek(0); f.truncate()
            f.write(json.dumps(b))
        return b


def put(name, who, entry=None):
    """Replaces the entry of `who` in a list of the board where it stands, or adds it; None takes it out."""
    def f(b):
        old = [i for i, e in enumerate(b[name]) if e['who'] == who]
        if entry and old:
            b[name][old[0]] = entry | {'who': who, 'since': b[name][old[0]]['since'] if name == 'queue' else time.time()}
        elif entry:
            b[name].append(entry | {'who': who, 'since': time.time()})
        else:
            b[name] = [e for e in b[name] if e['who'] != who]
    return board(f)


PORT = 8212


def show_page():
    """Starts the owner's page if nothing answers on its port. It goes on after the session that started it."""
    with socket.socket() as s:
        s.settimeout(0.3)
        if s.connect_ex(('127.0.0.1', PORT)) == 0:
            return
    subprocess.Popen([sys.executable, Path(__file__).resolve().with_name('page.py')], cwd='/', start_new_session=True,
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def text(turn):
    return f'{turn["who"]}, for: {turn["what"]}, until {time.strftime("%H:%M", time.localtime(turn["until"]))}'


def holder():
    return change(lambda old: (old, old))


def take(who, what, minutes=30):
    """None if it is ours now, otherwise the other's turn."""
    def f(old):
        if old and old['who'] != who:
            return old, old
        until = time.time() + 60 * minutes
        return {'who': who, 'what': what, 'until': max(until, old['until'] if old else 0)}, None
    other = change(f)
    if not other:
        put('queue', who)
    show_page()
    return other


def done(who):
    ok = change(lambda old: (old, False) if old and old['who'] != who else (None, True))
    if ok:
        put('asks', who)
    return ok


def main():
    a = sys.argv[1:]
    if not a:
        c = holder()
        print(f'taken by {text(c)}' if c else 'free')
        for e in board()['queue']:
            print(f'  waiting: {e["who"]}, for: {e["what"]}, {e["minutes"]:g} minutes')
        for e in board()['asks']:
            print(f'  the owner is asked by {e["who"]}: {"; ".join(e["steps"])}')
    elif a[0] == 'take' and len(a) in (3, 4):
        other = take(a[1], a[2], float(a[3]) if len(a) == 4 else 30)
        if other:
            sys.exit(f'taken by {text(other)}')
        print(f'yours: {text(holder())}')
        first = board()['queue'][:1]
        if first:
            print(f'  (waiting: {first[0]["who"]}, for: {first[0]["what"]})')
    elif a[0] == 'done' and len(a) == 2:
        if not done(a[1]):
            sys.exit(f'not yours: taken by {text(holder())}')
        queue = board()['queue']
        print(f'free; next in the queue, write to them: {queue[0]["who"]}' if queue else 'free')
    elif a[0] == 'wait' and len(a) in (3, 4):
        queue = put('queue', a[1], {'what': a[2], 'minutes': float(a[3]) if len(a) == 4 else 10} if a[2] else None)['queue']
        show_page()
        print('the queue: ' + (', '.join(e['who'] for e in queue) or 'empty'))
    elif a[0] == 'ask' and len(a) >= 3:
        steps = [s for s in a[2:] if s]
        put('asks', a[1], {'steps': steps} if steps else None)
        show_page()
        print('shown to the owner' if steps else 'taken down')
    else:
        sys.exit(__doc__)


if __name__ == '__main__':
    main()
