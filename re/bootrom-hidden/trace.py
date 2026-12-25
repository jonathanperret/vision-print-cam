from p import *
import sys, json, time
def preset(k=0):
    r=[0]*32
    for n in range(1,32):
        m = n if k==0 else 32-n
        r[n]=0x02100000+m*0x10000+0x100*m
    return r
def rn(v):
    for n in range(1,32):
        b=0x02100000+n*0x10100
        if abs(v-b)<0x8000: return f'r{n}{v-b:+#x}' if v!=b else f'r{n}'
    if 0x08000000<=v<0x09000000: return f'M[{rn((v&0xffffff)*4+0x02000000)}]'
    return f'{v:#x}'
def trace(p,a,fl=0,over=None,periods=range(1,15)):
    out=[]
    for per in periods:
        pre=preset(); pre.update if 0 else None
        for i,v in (over or {}).items(): pre[i]=v
        r=p.run(a,pre,period=per,flags=fl,scan=ARENA)
        pre[9]=pre[9] or p.back
        d=' '.join(f'r{i}={rn(r.regs[i])}' for i in range(32) if r.regs[i]!=pre[i])
        ch=' '.join(f'[{rn(x)}]={rn(y)}' for x,y in r.changes)
        line=f'{r.vector:x}@{r.epc:x} F{r.flag} {d} {ch}'
        open('history.jsonl','a').write(json.dumps(dict(t=time.strftime('%Y-%m-%d %H:%M:%S'),key=f'{a:x}/trace',raw=f'{a:x} F{1 if fl else 0} period {per} over {over}: {line}'))+'\n')
        if r.changed: p.fill()
        if not out or out[-1][1]!=line: out.append((per,line))
    return out
