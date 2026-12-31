"""Pack a Windows .res from a multi-size ICO. Python standard library only."""
from pathlib import Path
import struct
folder=Path(__file__).parent
def record(kind,id,data):
    header=struct.pack('<IIHHHHIHHII',len(data),32,65535,kind,65535,id,0,0x1030 if kind else 0,1033 if kind else 0,0,0)
    return header+data+b'\0'*(-len(data)%4)
ico=(folder/'Afterframe.ico').read_bytes()
count=struct.unpack_from('<H',ico,4)[0]
group=ico[:6]
res=record(0,0,b'')
for n in range(count):
    i=6+n*16
    length,offset=struct.unpack_from('<II',ico,i+8)
    image=ico[offset:offset+length]
    assert len(image)==length
    res+=record(3,n+1,image)
    group+=ico[i:i+12]+struct.pack('<H',n+1)
for n in range(1,6):
    res+=record(14,n,group)
(folder/'app.res').write_bytes(res)
