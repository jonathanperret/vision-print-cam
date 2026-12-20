import sys; import os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from waddir import rd
import re
def split(L):
    maps={};rest=[];cur=None
    for n,b in L:
        if re.fullmatch(r'E\dM\d',n): cur=n; maps[cur]=[]; continue
        if cur and n in('THINGS','LINEDEFS','SIDEDEFS','VERTEXES','SEGS','SSECTORS','NODES','SECTORS','REJECT','BLOCKMAP','SECLINES'):
            maps[cur].append((n,b)); continue
        cur=None; rest.append((n,b))
    return maps,rest
a,b=sys.argv[1:3]
A=rd(a);B=rd(b)
ma,ra=split(A);mb,rb=split(B)
print('maps',list(ma),list(mb))
for k in ma:
    if k in mb:
        print(k,'A lumps',[n for n,_ in ma[k]],'B',[n for n,_ in mb[k]])
        print(' same:',[x[0] for x,y in zip(ma[k],mb[k]) if x==y],' diff:',[(x[0],len(x[1]),len(y[1])) for x,y in zip(ma[k],mb[k]) if x!=y])
da=dict(ra);db=dict(rb)
print('rest: A only',[n for n in da if n not in db][:40]); print('B only',[n for n in db if n not in da][:40])
d=[n for n in da if n in db and da[n]!=db[n]]
print('rest differing',len(d),d[:40])
print('order same:', [n for n,_ in ra if n in db]==[n for n,_ in rb if n in da])
