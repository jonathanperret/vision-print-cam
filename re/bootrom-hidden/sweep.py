# sweep.py FROM TO FILE.json [variants]: one pass over the hidden KiB; after each run a self-test says whether the probe still works, else the camera is restarted
import json, sys, subprocess, time, os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0,'.')
from p import *
import detail, importlib
dm=[0,0]
M=os.environ.get('VPC_MAIN') or os.path.abspath(os.path.dirname(os.path.abspath(__file__))+'/../..')
F=sys.argv[3]
out=json.load(open(F)) if os.path.exists(F) else {}
def save(): json.dump(out,open(F,'w'))
def preset(k):
    r=[0]*32
    for n in range(1,32):
        m = n if k==0 else 32-n
        r[n]=0x02100000+m*0x10000+0x100*m
    return r
last=[0]
def status(text, force=False):
    if force or time.time()-last[0]>1:
        last[0]=time.time()
        try:
            if 'cur' in globals() and 'ROM probe (' not in text: detail.build(cur[0], 'froze the camera: waiting for a restart by hand' if 'froze' in text else 'stopped the program: restarting it' if 'restarting' in text else 'done')
        except Exception: pass
        subprocess.run(['python3',M+'/tools/camqueue/camqueue.py','take','vision-print-caméra',text,'30'],capture_output=True)
def progress(a):
    hang=sum(v=='HANG' for v in out.values())
    return f'ROM probe (from RAM, nothing written to the flash): now at 0x{a:x}, {time.strftime("%H:%M:%S")}. Each probe jumps into the hidden code at one address with known register values, a timer stops it a few instructions later, and the camera reports what changed. {len(out)} probes done in this pass; {hang} froze the camera ({", ".join(sorted(k[:6] for k,v in out.items() if v=="HANG"))}). Nobody needed unless a request shows here'
cur=[0]
def close(p):
    try:
        import usb.util; usb.util.dispose_resources(p.c.transport.device)
    except Exception: pass
def healthy(p):
    t=p.run(p.selftest,period=12)
    return t.vector==0x50 and p.selftest<=t.epc<=p.selftest+0x14
def note(key, what):
    # every try, kept: one line per probe in history.jsonl
    open('history.jsonl','a').write(json.dumps(dict(t=time.strftime('%Y-%m-%d %H:%M:%S'),key=key,result=what))+'\n')
def frozen():
    # the debug link is still listed but nothing answers: only the owner can restart it
    if b'= 13081' not in subprocess.run(['ioreg','-p','IOUSB','-l','-w0'],capture_output=True).stdout: return False
    q=None
    try: q=probe(); return False
    except BaseException: return True
    finally:
        if q: close(q)
def up():
    for n in range(4):
        if n and frozen(): break
        status(f'ROM probe, {time.strftime("%H:%M:%S")}: the probe at 0x{cur[0]:x} stopped the program; restarting it on the camera, try {n+1} (keys pressed over USB: Applications, 00probe). {len(out)} of 256 addresses done. Nobody needed', True)
        p=None
        try:
            p=probe(); p.fill()
            if healthy(p): return p
            close(p); p=None
            subprocess.run([M+'/.venv/bin/python',M+'/tools/apxd.py','reboot'],capture_output=True,timeout=20)
        except Exception as e: pass
        if p: close(p)
        time.sleep(3)
        subprocess.run(['./relaunch.sh'],capture_output=True,timeout=120)
    # frozen for good: the owner has to restart it
    C=['python3',M+'/tools/camqueue/camqueue.py']
    subprocess.run(C+['ask','vision-print-caméra','The camera is frozen by the ROM probe (a probe wrote to a hardware register): switch it off and on again, or press the reset button in the small hole, and leave it plugged in. The probe goes on by itself'],capture_output=True)
    status(f'ROM probe, {time.strftime("%H:%M:%S")}: the probe at 0x{cur[0]:x} froze the camera and it did not restart by itself; waiting for the owner to switch it off and on. {len(out)} of 256 addresses done', True)
    t=time.time()
    while time.time()-t<3600:
        time.sleep(3)
        if b'= 13080' in subprocess.run(['ioreg','-p','IOUSB','-l','-w0'],capture_output=True).stdout: break
    else: raise SystemExit('cannot bring the probe up')
    subprocess.run(C+['ask','vision-print-caméra',''],capture_output=True)
    return up()
variants=[(0,0x200),(1,0),(1,0x200)] if len(sys.argv)>4 else [(0,0)]
skip={k[:6] for k,v in json.load(open('pass1.json')).items() if v=='HANG'}|{'100054'} if len(sys.argv)>4 else set()
p=up()
lo,hi=int(sys.argv[1],16),int(sys.argv[2],16)
for a in (range(lo,hi,4) if lo<hi else range(lo,hi,-4)):
    if f'{a:x}' in skip: continue
    for k,fl in variants:
        key=f'{a:x}/{k}/{fl:x}'
        if key in out: continue
        cur[0]=a; status(progress(a))
        try:
            if os.path.getmtime('detail.py')!=dm[0] or os.path.getmtime('cand.py')!=dm[1]:
                dm[:]=[os.path.getmtime('detail.py'),os.path.getmtime('cand.py')]; importlib.reload(detail.cand); importlib.reload(detail)
            detail.build(a,'being probed')
        except Exception: pass
        pre=preset(k); out[key]='HANG'; save()
        try:
            r=p.run(a,pre,period=1,flags=fl,scan=ARENA)
            pre[9]=pre[9] or p.back
            out[key]=dict(v=r.vector,epc=r.epc,sr=r.sr,d={i:[pre[i],r.regs[i]] for i in range(32) if r.regs[i]!=pre[i]},n=r.changed,ch=r.changes)
            ok = healthy(p)
            if r.changed: p.fill()
        except Exception as e:
            ok=False
        note(key, out[key])
        if not ok:
            close(p)
            if out[key]!='HANG': out[key]['poison']=1
            save(); print(key,'-> restart',flush=True); p=up()
    save()
status('ROM probe: pass finished, reading the results. Nobody needed',True)
detail.build()
print('done',len(out))
