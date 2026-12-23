"""List every instruction that names an SPR in a range, grouped by function: python3 re/sensor/sprs.py LO HI   (e.g. b000 b200).
Indirect accesses (mtspr rX,rY,0 after l.ori rX,r0,0xb0NN) are found through the l.ori that loads the register number."""
import re,sys,bisect,os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from fn import load,function_starts
lo=int(sys.argv[1],16);hi=int(sys.argv[2],16)
ins=load();starts=function_starts(ins)
last=None
for a,x in ins:
    m=re.search(r'(?:l\.ori r\d+,r0|l\.m[tf]spr r\d+,r\d+),0x([0-9a-f]+)$',x)
    if m and lo<=int(m.group(1),16)<hi:
        f=starts[bisect.bisect_right(starts,a)-1]
        if f!=last: print('--- func %x'%f); last=f
        print('  %x: %s'%(a,x))
