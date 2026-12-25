# probes by hand that look after the camera: start the probe program, and when a probe leaves the camera frozen ask the owner, wait for it and start again
import os, sys, subprocess, time, json
os.chdir(os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0, '.')
from trace import *
import detail
M = os.environ.get('VPC_MAIN') or os.path.abspath('../..')
WHO = 'vision-print-caméra'
def usb(): return subprocess.run(['ioreg', '-p', 'IOUSB', '-l', '-w0'], capture_output=True).stdout
def claim(*a): subprocess.run(['python3', M + '/tools/camclaim.py', *a], capture_output=True)
def answers():
    try:
        p = probe()
        if p.run(p.selftest, period=12).vector == 0x50: return p
        close(p)
    except BaseException: pass
def close(p):
    try:
        import usb.util; usb.util.dispose_resources(p.c.transport.device)
    except Exception: pass
LAST = [None]
def start(what='ROM probe by hand'):
    """The probe program running and answering, whatever state the camera is in. With APPS/autostart.elf on the card the application starts it
    by itself after a restart; if it does not within 4 s, it is launched over USB. Listed and silent for 8 s: frozen, the owner is asked."""
    try: detail.build(LAST[0], 'took the probe program down; it is being started again') if LAST[0] else detail.build(None)
    except Exception: pass
    t0 = time.time(); since = {}
    while time.time() - t0 < 3600:
        u = usb()
        state = 'probe' if b'= 13081' in u else 'app' if b'= 13080' in u else 'none'
        since = {state: since.get(state, time.time())}
        age = time.time() - since[state]
        if state == 'probe':
            p = answers()
            if p:
                claim('ask', WHO, ''); p.fill(); return p
            if age > 8:
                claim('ask', WHO, 'The camera is frozen by the ROM probe: switch it off and on again (or press the reset button), leave it plugged in. The probe goes on by itself')
                while b'= 13081' in usb(): time.sleep(0.5)
                claim('ask', WHO, ''); since = {}
        elif state == 'app' and age > 4:
            subprocess.run('D=$(diskutil list external physical | grep -o "^/dev/disk[0-9]*" | tail -1); [ -n "$D" ] && diskutil unmountDisk $D', shell=True, capture_output=True)
            subprocess.run([M + '/.venv/bin/python', M + '/tools/ramlaunch.py', M + '/rust-sdk/romprobe/build/romprobe.elf', '--who', WHO, '--what', what], capture_output=True, timeout=120)
            since = {}
        time.sleep(0.3)
    raise SystemExit('cannot start the probe program')
def one(p, a, over=None, fl=0, period=1):
    """One probe, or None when it took the program down."""
    LAST[0] = a
    try: detail.build(a, 'being probed by hand' + (' with ' + ', '.join(f'r{i} = {v:#x}' for i, v in over.items()) if over else ''))
    except Exception: pass
    try: return trace(p, a, fl, over, periods=(period,))[0][1]
    except BaseException as e:
        open('history.jsonl', 'a').write(json.dumps(dict(t=time.strftime('%Y-%m-%d %H:%M:%S'), key=f'{a:x}/hand', result='HANG', raw=f'{a:x} F{1 if fl else 0} period {period} over {over}')) + '\n')
        close(p)
        return None
