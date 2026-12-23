"""Print the function(s) containing given addresses, compactly: python3 re/sensor/fn.py ADDR...
Also: fn.py callers ADDR   lists the functions that call ADDR;  fn.py range A B  prints raw lines."""
import re,sys,os
D=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
def load():
    ins=[]
    for l in open(os.path.join(D,'stock-211646.dis')):
        m=re.match(r'\s*([0-9a-f]+):\t((?:[0-9a-f]{2} ){4})\t(.*)',l)
        if m: ins.append((int(m.group(1),16),m.group(3).strip()))
    return ins
def function_starts(ins):   # the targets of the calls
    known={a for a,x in ins}
    return sorted({int(m.group(1),16) for a,x in ins if (m:=re.match(r'l\.jal 0x([0-9a-f]+)',x))}&known)
if __name__=='__main__':
    ins=load(); starts=function_starts(ins)
    import bisect
    def fstart(a):
        i=bisect.bisect_right(starts,a)-1
        return starts[i] if i>=0 else None
    if sys.argv[1]=='callers':
        for t in sys.argv[2:]:
            t=int(t,16)
            for a,x in ins:
                if re.match(r'l\.jal? 0x%x\b'%t,x): print('%x in func %x: %s'%(a,fstart(a) or 0,x))
    elif sys.argv[1]=='range':
        A=int(sys.argv[2],16);B=int(sys.argv[3],16)
        for a,x in ins:
            if A<=a<B: print('%x: %s'%(a,x))
    else:
        for t in sys.argv[1:]:
            t=int(t,16); s=fstart(t); e=starts[bisect.bisect_right(starts,t)] if bisect.bisect_right(starts,t)<len(starts) else 1<<32
            print('--- func %x..%x'%(s,e))
            for a,x in ins:
                if s<=a<e: print('%x: %s'%(a,x))
