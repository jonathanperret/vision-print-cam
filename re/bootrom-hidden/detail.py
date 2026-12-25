# the picture of the hidden KiB for the owner's page: run/camera-detail.html
import json, os, html, sys, importlib, re
import cand
D=os.path.dirname(os.path.abspath(__file__))+'/'
MAIN=os.environ.get('VPC_MAIN') or os.path.abspath(D+'../..')   # the folder whose run/ the owner's page reads
OUT=MAIN+'/run/camera-detail.html'
def rn(v):
    for n in range(1,32):
        b=0x02100000+n*0x10100
        if abs(v-b)<0x8000: return f'r{n}{v-b:+#x}' if v!=b else f'r{n}'
    if 0x08000000<=v<0x09000000: return f'word at {rn((v&0xffffff)*4+0x02000000)}'
    return f'{v:#x}'
def load(n):
    try: return json.load(open(D+n))
    except Exception: return {}
REGIONS=[(0x000,0x054,'Entry table: one jump every 8 bytes to the readable ROM (reset, interrupt, loader helpers)'),
 (0x054,0x080,'Two more jumps (to 0x100174 and 0x100198) two returns from an exception (l.rfe, 0x54 and 0x74), three words that change nothing (0x58, 0x70, 0x78), zero words, and 0x6c, a call past the end of the ROM'),
 (0x080,0x0a4,'Routine: calls 0x1001c4 with the word at 4(r3)'),
 (0x0a4,0x0ec,'Routine: compares two words of the structure in r3, and calls 0x1001c4 with the second, XOR 0x5e0651f1 only when they are equal'),
 (0x0ec,0x174,'Dispatcher on the number in r4: 0 and 4 return; 1 calls 0x100bdc; 2 calls 0x100c00; 3 calls 0x1000a4; 5 calls 0x103b08 (reads register 0x9268); 6 calls 0x103ad8 (clears bit 5 of 0x9000); 7 calls 0x100080'),
 (0x174,0x1c4,'Two entry points: 0x100174 calls the dispatcher with number r4 & 3 (before a read); 0x100198 with number ((r4 >> 2) & 3) + 4'),
 (0x1c4,0x1f8,'Routine taking a key in r3: writes it to register 0x9268, 0xeff43caf to 0x9264, sets bit 5 of register 0x9000 (the flash SPI control) and returns'),
 (0x1f8,0x300,'Padding: 66 zero words (each a jump to itself)'),
 (0x300,0x400,'Start-up routine (reset goes here): saves registers, sets bit 0 of register 0x8850, clears bits 0 and 1 of 0x8848, calls four set-up routines, then walks the table of start-up sources at 0x106234 from its last entry to its first; the loop continues at 0x100400')]
def nexts(a):
    """where the instruction at A can go on to, from what has been worked out"""
    t=cand.C.get(a,('',''))[0]
    m=re.match(r'l\.(jal|j|bf|bnf) 0x([0-9a-f]+)',t)
    if m:
        x=int(m.group(2),16)
        return [x] if m.group(1) in ('j','jal') else [a+4,x]
    if t.startswith(('l.jr','l.rfe')) or t.startswith('l.jalr'): return []
    return [a+4]
def inside(a): return 0x100000<=a<0x100400
def covered(a,epc):
    """the hidden instructions a run executed: from its entry A to where it was stopped (that one was not executed)"""
    if not inside(a): return []
    if epc==a: return [a]
    if epc is not None and inside(epc):
        paths=[[a]]
        for _ in range(40):
            more=[]
            for p in paths:
                for x in nexts(p[-1]):
                    if x==epc: return p
                    if inside(x) and x not in p: more.append(p+[x])
            paths=more[:64]
            if not paths: break
        return [a]
    if epc is None: return [a]
    p=[a]                       # stopped outside: straight on until the code leaves the hidden part
    for _ in range(16):
        n=nexts(p[-1])
        if len(n)!=1 or not inside(n[0]) or n[0] in p: break
        p.append(n[0])
    return p
def tries():
    """for each address: the runs that executed it (ok), those that took the program down from it (froze), and how many of them came before it was settled (used)"""
    n={}
    settled=getattr(cand,'SETTLED',{})
    try: lines=list(open(D+'history.jsonl'))
    except Exception: lines=[]
    for l in lines:
        try:
            e=json.loads(l)
            if e['key']=='by hand': continue
            a=int(e['key'].split('/')[0],16); r=e.get('result'); epc=None; k='ok'
            if r=='HANG': k='froze'
            elif not e.get('valid',True): k='bad'
            elif isinstance(r,dict): epc=r['epc']
            else:
                m=re.search(r': [0-9a-f]+@([0-9a-f]+)',e.get('raw',''))
                if not m: continue
                epc=int(m.group(1),16)
            for x in (e.get('through',[a]) if k!='ok' else covered(a,epc)):
                c=n.setdefault(x,{'ok':0,'froze':0,'bad':0,'used':0,'cal':0}); c[k]+=1
                if k!='bad' and e['t']<=settled.get(x,'2026-12-25 12:50'): c['used']+=1
        except Exception: pass
    return n
def build(current=None, doing='probing'):
    hist=tries()
    p1=load('pass1.json'); p0=load('sweep.json')
    cells=[]; count={'likely':0,'known':0,'seen':0,'froze':0,'todo':0}
    for a in range(0x100000,0x100400,4):
        k=f'{a:x}/0/0'; v=p1.get(k)
        if v is None and a<=0x10006c: v=p0.get(k)
        off=a-0x100000
        if v is None: c,t='todo','not probed yet'
        elif v=='HANG': c,t='froze','froze the camera (probably a write to a hardware register)'
        else:
            d=', '.join(f'r{i} = {rn(x[1])}' for i,x in v['d'].items())
            ch=', '.join(f'[{rn(x)}] = {rn(y)}' for x,y in v['ch'])
            nothing = v['epc']==a and not v['d'] and not v['ch']
            t=f"stopped at {v['epc']:#x}" + (f'; {d}' if d else '') + (f'; wrote {ch}' if ch else '') + ('; does nothing' if nothing else '')
            c='seen'
        k=cand.C.get(a)
        if k and ('froze' not in c or k[1] in 'SL'): c={'S':'known','L':'likely','O':'seen'}[k[1]] if c!='todo' else c
        if k: t=f'{k[0]}  ({ {"S":"sure","L":"likely","O":"open"}[k[1]] })  Probe: '+t
        if a==current: c+=' now'
        count[c.split()[0]]+=1
        h3=hist.get(a,{'ok':0,'froze':0,'bad':0,'used':0,'cal':0}); n=h3['used'] if (k and k[1] in 'SL') else h3['ok']+h3['froze']
        t+=f"  Runs that executed it: {h3['ok']+h3['froze']}, of which {h3['used']} before it was settled; {h3['froze']} of them froze or stopped the program" + (f", {h3['bad']} did not reach the code" if h3['bad'] else '') + (f", {h3['cal']} timing runs by hand, not counted" if h3['cal'] else '')
        cells.append(f'<i class="{c}">{n or ""}<span><b>{a:#x}</b> {html.escape(t)}</span></i>')
    rows=''.join(f'<div class="r"><b>{0x100000+r*0x40:#x}</b>'+''.join(cells[r*16:r*16+16])+'</div>' for r in range(16))
    reg=''.join(f'<li><b>{0x100000+a:#x}–{0x100000+b-1:#x}</b> {html.escape(t)}</li>' for a,b,t in REGIONS)
    lst=''.join(f'<tr class="{l}"><td>{a:#x}</td><td>{html.escape(t)}</td><td>{ {"S":"sure","L":"likely","O":"open"}[l] }</td></tr>' for a,(t,l) in sorted(cand.C.items()) if 'a zero word' not in t)
    import time
    done=256-count['todo']
    now=(f'<p id="now"><b>{current:#x}</b> {doing} &middot; {done} of 256 addresses probed &middot; {time.strftime("%H:%M:%S")}</p>' if current else f'<p id="now">No probe running &middot; {done} of 256 addresses probed</p>')
    h=f'''<style>
#now{{font-size:18px;margin-bottom:10px}} #now b{{font:600 18px ui-monospace,monospace;background:var(--ink);color:var(--paper);padding:2px 8px;border-radius:4px;margin-right:6px}}
@keyframes pulse{{50%{{opacity:.25}}}} #map .now{{animation:pulse 1s infinite}}
#cand{{border-collapse:collapse;font:12px/1.5 ui-monospace,monospace;margin-top:8px;width:100%}} #cand td{{padding:1px 10px 1px 0;vertical-align:top}} #cand td:last-child{{font-family:system-ui;color:var(--soft)}} #cand .O td:nth-child(2){{font-family:system-ui;font-size:13px;color:var(--soft)}} #cand .S td:first-child{{border-left:3px solid #2e9e5b;padding-left:6px}} #cand .L td:first-child{{border-left:3px solid #8fce6a;padding-left:6px}} #cand .O td:first-child{{border-left:3px solid #3b82c4;padding-left:6px}}
#map .r{{display:flex;gap:2px;margin-bottom:2px;align-items:center}} #map .r b{{font:12px ui-monospace,monospace;width:76px;color:var(--soft);font-weight:400}}
#map i{{width:26px;height:18px;border-radius:3px;display:block;font:10px/18px ui-monospace,monospace;font-style:normal;text-align:center;color:#fff}} #map .todo,#map .likely{{color:#222}} #map .known{{background:#2e9e5b}} #map .seen{{background:#3b82c4}} #map .likely{{background:#8fce6a}} #map .froze{{background:#d0483a}} #map .todo{{background:var(--line)}}
#map{{position:relative;padding-bottom:64px}} #map i span{{color:var(--ink);background:var(--paper);text-align:left;display:none;position:absolute;left:0;right:0;bottom:0;height:58px;overflow:hidden;font:13px/1.4 system-ui,sans-serif;font-style:normal;border-top:1px solid var(--line);padding-top:6px}}
#map i:hover{{outline:2px solid var(--ink);outline-offset:1px}} #map i:hover span{{display:block}} #map i span b{{font:12px ui-monospace,monospace}}
#map .now{{outline:2px solid var(--ink);outline-offset:1px}} #key{{display:flex;flex-wrap:wrap;gap:6px 16px;font-size:13px;margin:10px 0}} #key i{{display:inline-block;width:12px;height:12px;border-radius:2px;margin-right:5px;vertical-align:-1px}}
#regions{{font-size:13px;padding-left:1.2em;margin-top:8px}} #regions li{{margin-top:4px}} #regions b{{font:12px ui-monospace,monospace}}
</style>
{now}<p style="font-size:14px">The hidden first KiB of the BootROM (0x100000–0x1003ff), one square per instruction word, 16 per row. Point at a square: what its probe showed appears under the map. The number in a square is how many times that address was probed; it stops counting once the instruction is worked out, and keeps counting for the squares still open.</p>
<div id="map" style="margin-top:10px">{rows}</div>
<div id="key"><span><i style="background:#2e9e5b"></i>Instruction worked out ({count['known']})</span><span><i style="background:#8fce6a"></i>Likely instruction ({count['likely']})</span><span><i style="background:#3b82c4"></i>Probed, still open ({count['seen']})</span><span><i style="background:#d0483a"></i>Froze the camera ({count['froze']})</span><span><i style="background:var(--line)"></i>Not probed yet ({count['todo']})</span></div>
<ul id="regions">{reg}</ul>
<h2 style="margin-top:18px">Candidate instructions</h2><p style="font-size:13px" class="soft">Worked out by hand from the probes; a second pass with other register values is still to confirm the "likely" ones. Runs of words that do nothing are left out.</p>
<table id="cand">{lst}</table>'''
    tmp=OUT+'.tmp'; open(tmp,'w').write(h); os.replace(tmp,OUT)
    return count
if __name__=='__main__': print(build())
