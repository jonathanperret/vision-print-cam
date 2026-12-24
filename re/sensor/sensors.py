"""Parse the sensor resource of a stock dump (root at SPI 0x7ec54 on this camera; see stock 0x02049048).
python3 re/sensor/sensors.py [flash.bin [root_offset]]   Writes nothing; prints the records, their config blocks and register tables."""
import struct,sys,hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
flash=Path(sys.argv[1]) if len(sys.argv)>1 else ROOT/'dumps/stock-flash.bin'
root=int(sys.argv[2],16) if len(sys.argv)>2 else 0x7ec54
d=flash.read_bytes()
hdr=struct.unpack_from('<16I',d,root)
print('root 0x%x header words:'%root,' '.join('%x'%w for w in hdr))
toff,tsize,esize=hdr[0],hdr[1],hdr[2]
n=tsize//esize
print('table at SPI 0x%x, %d bytes, record %d bytes -> %d records'%(root+toff,tsize,esize,n))
out={}
for i in range(n):
    e=root+toff+i*esize
    rec=d[e:e+esize]
    cfg_off,cfg_len,tab_off,tab_len=struct.unpack_from('<4I',rec,0)
    ident,wa,ra,aw,dw,_,idreg=struct.unpack_from('<5BBH',rec,64)
    print('\n[%d] record SPI 0x%x: id %02x  write/read %02x/%02x  addr bytes %d  data bytes %d  id register %04x'%(i,e,ident,wa,ra,aw,dw,idreg))
    print('    words 16..60:',' '.join('%x'%w for w in struct.unpack_from('<12I',rec,16)))
    cfg=d[root+cfg_off:root+cfg_off+cfg_len]
    print('    config SPI 0x%x len %d; first words:'%(root+cfg_off,cfg_len),' '.join('%x'%w for w in struct.unpack_from('<24I',cfg,0)))
    tab=d[root+tab_off:root+tab_off+tab_len]
    step=aw+dw
    end=next((k for k in range(0,len(tab),step) if tab[k]==0xff and tab[k+1]==0xff),len(tab))
    pairs=tab[:end]
    print('    table SPI 0x%x len %d; %d entries before ffff; sha256 %s'%(root+tab_off,tab_len,end//step,hashlib.sha256(pairs).hexdigest()[:16]))
    print('    first entries:',pairs[:24].hex(' '))
    out[i]=(rec,cfg,pairs)
for i,(rec,cfg,pairs) in out.items(): print('config[%d] bytes:'%i,cfg.hex(' '))
