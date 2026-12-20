import re,sys,hashlib,pickle
def load(n):
    ins=[]
    for l in open(n+'.dis'):
        m=re.match(r'\s*([0-9a-f]+):\t(?:[0-9a-f]{2} ){4}\t(.*)',l)
        if m: ins.append((int(m.group(1),16),m.group(2).strip()))
    return ins
def funcs(ins):
    # function starts = jal targets
    idx={a:i for i,(a,t) in enumerate(ins)}
    starts=set()
    for a,t in ins:
        m=re.match(r'l\.jal 0x([0-9a-f]+)',t)
        if m and int(m.group(1),16) in idx: starts.add(int(m.group(1),16))
    starts=sorted(starts); out={}
    for k,s in enumerate(starts):
        e=starts[k+1] if k+1<len(starts) else ins[-1][0]
        body=[ins[i] for i in range(idx[s],idx[e])]
        # cut at first l.jr r9
        for j,(a,t) in enumerate(body):
            if t=='l.jr r9': body=body[:j+1]; break
        out[s]=body
    return out
def norm(body,start):
    o=[]
    for a,t in body:
        t=re.sub(r'(l\.jal) 0x[0-9a-f]+',r'\1 F',t)
        t=re.sub(r'(l\.(?:j|bf|bnf)) 0x([0-9a-f]+)',lambda m:'%s +%d'%(m.group(1),int(m.group(2),16)-a),t)
        t=re.sub(r'(l\.movhi r\d+),0x20[0-9a-f]$',r'\1,D',t)
        o.append(t)
    return o
if __name__=='__main__':
    res={}
    for n in sys.argv[1:]:
        f=funcs(load(n)); res[n]={s:norm(b,s) for s,b in f.items()}
        print(n,len(f),'functions')
    pickle.dump(res,open('funcs.pkl','wb'))
