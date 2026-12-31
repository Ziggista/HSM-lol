"""Partition table JSON + slot image -> flash image.  Flag words as read from a
real board in pico2hsm's boot_slot.rs tests."""
import json,struct,sys
j,img,out,size=sys.argv[1:]; size=int(size)
pt=json.load(open(j)); W=[0,0xFC008000]
k=lambda s:int(s.rstrip('K'))*1024
for p in pt['partitions']:
    s,n=k(p['start']),k(p['size']); perm=0xFC000000 if p['permissions']['bootloader'] else 0x0C000000
    fl=0x21001 if p['name']=='fw-a' else 0x11601
    nm=bytes([len(p['name'])])+p['name'].encode(); nm+=b'\0'*(-len(nm)%4)
    if p['id']==0: base=s
    W+=[perm|(s//4096)|((s+n)//4096-1)<<13,perm|fl,p['id'],0]+list(struct.unpack(f'<{len(nm)//4}I',nm))
n=len(W); W[0]=0x0A|n<<8|len(pt['partitions'])<<24
V=[0x10000248&0xFFFF|0,0] # unused
B=[0xFFFFDED3]+W+[0xFF|n<<8,0,0xAB123579]
f=bytearray(b'\xff'*size); b=struct.pack(f'<{len(B)}I',*B); f[:len(b)]=b
d=open(img,'rb').read(); f[base:base+len(d)]=d; open(out,'wb').write(f)
