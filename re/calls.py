"""List calls to given functions with the constant arguments set just before: python3 re/calls.py NAME TARGET...  (rough: "?" = not a constant)."""
import re,sys
name=sys.argv[1]; targets=[int(x,16) for x in sys.argv[2:]]
ins=[]
import os
for l in open(os.path.join(os.path.dirname(os.path.abspath(__file__)),name+'.dis')):
    m=re.match(r'\s*([0-9a-f]+):\t(?:[0-9a-f]{2} ){4}\t(.*)',l)
    if m: ins.append((int(m.group(1),16),m.group(2).strip()))
for i,(a,t) in enumerate(ins):
    m=re.match(r'l\.jal 0x([0-9a-f]+)',t)
    if m and int(m.group(1),16) in targets:
        regs={}
        # no delay slot: args set before the jal. scan back until previous jal/jr/branch
        for j in range(i-1,max(i-14,0),-1):
            tt=ins[j][1]
            if re.match(r'l\.(jal|jr|jalr|j|bf|bnf)\b',tt): break
            mm=re.match(r'l\.addi (r[3-6]),r0,(-?\d+)',tt) or re.match(r'l\.ori (r[3-6]),r0,0x([0-9a-f]+)',tt)
            if mm and mm.group(1) not in regs:
                v=mm.group(2); regs[mm.group(1)]=hex(int(v,16) if 'ori' in tt else int(v))
            else:
                mm=re.match(r'l\.\w+ (r[3-6]),',tt)
                if mm and mm.group(1) not in regs: regs[mm.group(1)]='?'
        print('%x -> %x  %s'%(a,int(m.group(1),16),' '.join('%s=%s'%(k,regs.get(k,'-')) for k in('r3','r4','r5','r6'))))
