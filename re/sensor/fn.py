"""Print the function(s) containing given addresses, compactly: python3 re/sensor/fn.py NAME ADDR...  (NAME: stock-211646, vision, silver).
Also: fn.py NAME callers ADDR   lists the functions that call ADDR;  fn.py NAME range A B  prints raw lines."""
import pickle,re,sys,os
D=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def load(name):
    ins=[]
    for l in open(os.path.join(D,name+'.dis')):
        m=re.match(r'\s*([0-9a-f]+):\t((?:[0-9a-f]{2} ){4})\t(.*)',l)
        if m: ins.append((int(m.group(1),16),m.group(3).strip()))
    return ins
if __name__=='__main__':
    name=sys.argv[1]; ins=load(name); R=pickle.load(open(D+'/funcs.pkl','rb'))[name]
    starts=sorted(R)
    import bisect
    def fstart(a):
        i=bisect.bisect_right(starts,a)-1
        return starts[i] if i>=0 else None
    if sys.argv[2]=='callers':
        for t in sys.argv[3:]:
            t=int(t,16)
            for a,x in ins:
                if re.match(r'l\.jal? 0x%x\b'%t,x): print('%x in func %x: %s'%(a,fstart(a) or 0,x))
    elif sys.argv[2]=='range':
        A=int(sys.argv[3],16);B=int(sys.argv[4],16)
        for a,x in ins:
            if A<=a<B: print('%x: %s'%(a,x))
    else:
        for t in sys.argv[2:]:
            t=int(t,16); s=fstart(t); e=starts[bisect.bisect_right(starts,t)] if bisect.bisect_right(starts,t)<len(starts) else 1<<32
            print('--- %s func %x..%x'%(name,s,e))
            for a,x in ins:
                if s<=a<e: print('%x: %s'%(a,x))
