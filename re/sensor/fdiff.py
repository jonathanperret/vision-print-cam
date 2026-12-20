"""Instruction-level diff of two functions: python3 re/sensor/fdiff.py NAME1 ADDR1 NAME2 ADDR2  (branch targets shown relative to the function start)."""
import re,sys,pickle,bisect,os,difflib
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from fn import load,D
R=pickle.load(open(D+'/funcs.pkl','rb'))
def body(name,a):
    starts=sorted(R[name]);i=bisect.bisect_right(starts,a)-1;s=starts[i];e=starts[i+1]
    out=[]
    for x,t in load(name):
        if s<=x<e:
            t=re.sub(r'(l\.(?:bf|bnf|j)) 0x([0-9a-f]+)',lambda m:'%s +%x'%(m.group(1),int(m.group(2),16)-s) if s<=int(m.group(2),16)<e else m.group(0),t)
            out.append(t)
    return out
a=body(sys.argv[1],int(sys.argv[2],16));b=body(sys.argv[3],int(sys.argv[4],16))
print('%d vs %d instructions'%(len(a),len(b)))
n=0
for l in difflib.unified_diff(a,b,sys.argv[1],sys.argv[3],lineterm='',n=1):
    print(l);n+=1
if not n: print('identical')
