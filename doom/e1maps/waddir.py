import struct,sys
def rd(p):
    d=open(p,'rb').read(); m,c,o=struct.unpack_from('<4sii',d,0)
    L=[]
    for i in range(c):
        pos,sz,n=struct.unpack_from('<ii8s',d,o+16*i); L.append((n.rstrip(b'\0').decode('latin1'),d[pos:pos+sz] if sz else b''))
    return L
