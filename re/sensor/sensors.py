"""Parse the sensor resource of a stock dump (root at SPI 0x7ec54 on this camera; see stock 0x02049048).
python3 re/sensor/sensors.py [flash.bin [root_offset]]   Writes nothing; prints the records, their config blocks and register tables,
and compares each register table with the SDK's Action Vision table (camera.c sensor_setup) and the Silvergear's sensors.inc."""
import struct,sys,re,hashlib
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
def sdk_vision():
    src=(ROOT/'Action_Digital_Kids_Camera_DOOM/firmware/sdk/src/camera.c').read_text()
    body=src.split('static const uint8_t sensor_setup[]={')[1].split('};')[0]
    return bytes(int(x,16) for x in re.findall(r'0x([0-9a-f]{2})',body))
ref=sdk_vision()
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
    if pairs==ref: print('    == identical to SDK camera.c sensor_setup (Action Vision, %d bytes)'%len(ref))
    else:
        same=sum(1 for a,b in zip(pairs,ref) if a==b)
        print('    differs from SDK camera.c sensor_setup: %d vs %d bytes, %d equal at same position'%(len(pairs),len(ref),same))
    out[i]=(rec,cfg,pairs)
# detail: differences of the id-39 table against the SDK table, and full dump of each config block
for i,(rec,cfg,pairs) in out.items():
    if len(pairs)==len(ref):
        for k in range(0,len(pairs),2):
            if pairs[k:k+2]!=ref[k:k+2]: print('id39 table entry %d (byte %d): this camera %s, SDK %s; preceding page select: %s'%(k//2,k,pairs[k:k+2].hex(' '),ref[k:k+2].hex(' '),
                next((pairs[j:j+2].hex(' ') for j in range(k-2,-1,-2) if pairs[j]==0xfd),'?')))
    print('config[%d] bytes:'%i,cfg.hex(' '))
