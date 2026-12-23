"""Find a function of one firmware in another: python3 re/lookup.py SRC DST ADDR...  (names: stock-211646, vision, silver)."""
import pickle,re,sys
import os
D=os.path.dirname(os.path.abspath(__file__))
R=pickle.load(open(D+'/funcs.pkl','rb')); idx=pickle.load(open(D+'/idx.pkl','rb'))
def strict(b): return tuple(re.sub(r'l\.ori (r\d+),\1,0x[0-9a-f]+$',r'l.ori \1,\1,DLO',t) if i>0 and b[i-1].endswith(',D') else t for i,t in enumerate(b))
src=sys.argv[1]; dst=sys.argv[2]
for a in sys.argv[3:]:
    a=int(a,16)
    # containing function
    cands=[s for s in R[src] if s<=a]; s=max(cands) if cands else None
    b=R[src].get(s)
    if b is None: print('%x: not in a function'%a); continue
    m=idx[dst].get(strict(b))
    print('%s %x (func %x, %d ins) -> %s %s'%(src,a,s,len(b),dst,[hex(x) for x in m] if m else 'NO EXACT MATCH'))
