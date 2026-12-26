# probes by hand that look after the camera: start the probe program, and when a probe leaves the camera frozen ask the owner, wait for it and start again
import os, sys, subprocess, time, json
os.chdir(os.path.dirname(os.path.abspath(__file__))); sys.path.insert(0, '.')
from trace import *
import detail
M = os.environ.get('VPC_MAIN') or os.path.abspath('../..')
WHO = 'vision-print-caméra'
def usb(): return subprocess.run(['ioreg', '-p', 'IOUSB', '-l', '-w0'], capture_output=True).stdout
def queue(*a): return subprocess.run(['python3', M + '/tools/camqueue/camqueue.py', *a], capture_output=True)
def answers():
    p = None
    try:
        p = probe()
        if p.run(p.selftest, period=12).vector == 0x50: return p
    except BaseException: pass
    if p: close(p)
    import gc; gc.collect()
def close(p):
    try:
        import usb.util; usb.util.dispose_resources(p.c.transport.device)
    except Exception: pass
def drain():
    """Reads away replies that nobody read: with one left, every request gets the reply to the one before it."""
    try: c = apxd.client()
    except BaseException: return 0
    n = 0
    try:
        while n < 20: c.transport.device.read(0x81, 16384, timeout=200); n += 1
    except BaseException: pass
    finally:
        try: c.transport.close()
        except Exception: pass
    return n
def alive():
    drain()
    try: c = apxd.client()
    except BaseException: return False
    try: c.info(); return True
    except BaseException: return False
    finally:
        try: c.transport.close()
        except Exception: pass
def launch(what):
    if queue('take', WHO, what).returncode: raise SystemExit('another session has the camera (tools/camqueue/camqueue.py)')
    subprocess.run([M + '/.venv/bin/python', M + '/tools/ramlaunch.py', M + '/rust-sdk/romprobe/build/romprobe.elf'], capture_output=True, timeout=120)
LAST = [None]
def start(what='ROM probe by hand'):
    """The probe program running and answering, whatever state the camera is in. With APPS/autostart.elf on the card the application starts it
    by itself after a restart; if it does not within 4 s, it is launched over USB. Listed and silent for 8 s: frozen, the owner is asked."""
    try: detail.build(LAST[0], 'took the probe program down; it is being started again') if LAST[0] else detail.build(None)
    except Exception: pass
    t0 = time.time(); since = {}; tried = False
    while time.time() - t0 < 3600:
        u = usb()
        state = 'probe' if b'= 13081' in u else 'app' if b'= 13080' in u else 'none'
        since = {state: since.get(state, time.time())}
        age = time.time() - since[state]
        if state == 'probe':
            p = answers()
            if not p and drain(): p = answers()
            if p:
                queue('ask', WHO, ''); p.fill(); return p
            if age > 8 and alive():         # it answers: only the tests' own exchange is out of step
                launch(what); since = {}
            elif age > 8:
                queue('ask', WHO, 'The camera is frozen by the ROM probe: switch it off and on again (or press the reset button), leave it plugged in. The probe goes on by itself')
                while b'= 13081' in usb(): time.sleep(0.5)
                queue('ask', WHO, ''); since = {}; tried = False
        elif state == 'app' and age > 4:
            launch(what)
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

# the chip's special registers, by the debug link. (Before 2026-12-25 16:00: two routines written to RAM and run; what was written could still be in the
# data cache, and the CPU ran something else.)
def spr(p, n): return int.from_bytes(p.c.read(n, 4, space=apxd.Space.SPR, width=4), 'little')
def spr_write(p, n, v): p.c.write(n, v.to_bytes(4, 'little'), space=apxd.Space.SPR, width=4)

def steps(p, a, over=None, fl=0, most=24, stop=lambda epc: False, log=True, scan=ARENA):
    """The run from A one instruction at a time: the timer's period and the one-cycle delay before the jump (8 of them to a period) are stepped
    together, so each run stops one instruction later than the one before. Gives [(stop address, registers changed, flag, memory changed)]."""
    pre = preset()
    for i, v in (over or {}).items(): pre[i] = v
    out = []; last = None
    for k in range(most + 32):
        per, sled = 1 + k // 8, 7 - k % 8
        pos = None
        if log:
            with open('history.jsonl', 'a+') as f:
                f.seek(0, 2); pos = f.tell(); f.write(json.dumps(dict(t=time.strftime('%Y-%m-%d %H:%M:%S'), key=f'{a:x}/step', result='HANG', raw=f'{a:x} F{fl>>9} step {k} over {over}: did not come back')) + '\n')
        r = p.run(a, list(pre), period=per, sled=sled, flags=fl, scan=scan)
        if pos is not None:
            with open('history.jsonl', 'r+') as f: f.truncate(pos)          # it came back: the line written below takes its place
        if r.changed: p.fill()
        ref = list(pre); ref[9] = ref[9] or p.back
        d = ' '.join(f'r{i}={rn(r.regs[i])}' for i in range(32) if r.regs[i] != ref[i])
        ch = ' '.join(f'[{rn(x)}]={rn(y)}' for x, y in r.changes)
        line = (r.epc, f'F{r.flag} {d} {ch}'.strip(), r.vector)
        if log: open('history.jsonl', 'a').write(json.dumps(dict(t=time.strftime('%Y-%m-%d %H:%M:%S'), key=f'{a:x}/step', raw=f'{a:x} F{fl>>9} step {k} over {over}: {r.vector:x}@{r.epc:x} {line[1]}')) + '\n')
        if r.epc >> 20 == 0x20: continue          # stopped in our own code, before the jump
        if line != last: out.append(line)
        last = line
        if len(out) > most or r.vector != 0x50 or stop(r.epc) or not (0x100000 <= r.epc < 0x108000): break
    return out
