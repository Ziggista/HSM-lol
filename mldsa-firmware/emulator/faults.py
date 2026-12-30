"""Damage the storage of an emulated three-copy board under the real firmware.
usage: faults.py make DIR | faults.py CASE DIR"""
import os, sys, shutil, io, contextlib
case,D=sys.argv[1:3]; sys.argv=['e2e','raid']
import e2e; from e2e import *
KS,BIND,LOG,TAGS=0x101000,0xD8000,0xE0000,0xFC000; S=4096
class Dut(Dev):
    def __init__(s,f): s.name,s.f,s.seed,s.chips,s.chip=case,f,7,['a','b'],False
def files(f): return [f,f+'.a',f+'.b']+([f+'.fuses'] if REL else [])
def edit(p,at,data):
    with open(p,'r+b') as h: h.seek(at); h.write(data)
def used(p,base,n):
    b=open(p,'rb').read(); return [i for i in range(n) if b[base+i*S:base+i*S+S].strip(b'\xff')]
def health(d,check=False):
    d.select()
    if check: assert d.tx(bytes([0x80,0x54,0x48,1,0]))[1]==0x6982; assert d.tx(bytes([0,0x20,0,0x81,len(PIN)])+PIN.encode())[1]==0x9000
    o,sw=d.tx(bytes([0x80,0x54,0x48,int(check),0])); assert sw==0x9000,hex(sw); return ca.health(o)[0].splitlines()
def counts(h): return [int(l.split(': ')[1]) for l in h[2:]]   # internal A B log binding lost errors life
def signs(d,n='x'):
    if os.path.exists(n+'.pem'): os.remove(n+'.pem')
    with contextlib.redirect_stdout(io.StringIO()): tool(d,'root','--key','1','--cn','Lab Root','--out',n+'.pem')
    c=x509.load_pem_x509_certificate(open(n+'.pem','rb').read()); c.verify_directly_issued_by(c)
    p=c.public_key().public_bytes_raw() if hasattr(c.public_key(),'public_bytes_raw') else None
    assert open(D+'/pub','rb').read()==p,'a different key'
if case=='make':
    os.makedirs(D); d=Dev('A',7); init(d); tool(d,'keygen','--key','1','--pub','p'); 
    c=S.load_pem_public_key if 0 else __import__('cryptography.hazmat.primitives.serialization',fromlist=['x']).load_pem_public_key(open('p','rb').read())
    open(D+'/pub','wb').write(c.public_bytes_raw()); signs(d)
    # one wrong PIN, so the counter log has a try to forget
    d.select(); print('wrong PIN',hex(d.tx(bytes.fromhex('0020008106')+b'999999')[1])); d.say('quit'); d.p.wait()
    for p,n in zip(files(d.f),files('f')): shutil.copy(p,f'{D}/{n}')
    print('made'); sys.exit()
f=W+'/f'
for n in files(''): shutil.copy(f'{D}/f{n}',f+n)
F,A,B=files(f)[:3]; junk=os.urandom(S); d=Dut(f)
def wreck(p,base,ss):
    for i in ss: edit(p,base+i*S,junk)
def boot_ok(want,tries=None):
    d.start(); h=health(d); c=counts(h); print(case,c,h[0],h[1])
    if tries is not None:
        d.select(); sw=d.tx(bytes.fromhex('00200081'))[1]; print('PIN tries',hex(sw)); assert sw==tries
    signs(d); assert want(c),c; d.say('quit'); d.p.wait(); d.start(); h=health(d); assert sum(counts(h)[:7])==0 and 'in use' in h[0] and 'in use' in h[1],h
if case=='internal': n=used(F,KS,255); wreck(F,KS,range(255)); boot_ok(lambda c:c[0]==255 and c[5]==0)
elif case=='two-copies': wreck(F,KS,range(255)); wreck(A,0,range(256)); boot_ok(lambda c:c[0]==255 and c[1]==255 and c[5]==0)
elif case=='bits':  # a different flipped byte in every copy of every used sector
    for i in used(F,KS,255):
        for p,b,o in ((F,KS,100),(A,0,900),(B,0,3000)):
            at=b+i*S+o; x=open(p,'rb').read()[at]; edit(p,at,bytes([x^0x41]))
    boot_ok(lambda c:c[0]>=4 and c[5]==0)
elif case=='binding': wreck(F,BIND,used(F,BIND,8)); boot_ok(lambda c:c[4]==1)
elif case=='counters': wreck(F,LOG,[i for i in used(F,LOG,8)]); boot_ok(lambda c:c[3]==1,tries=0x63C2)
elif case=='tags': wreck(F,TAGS,range(4)); boot_ok(lambda c:c[5]==0)
elif case=='new-chips':
    for p in (A,B): open(p,'wb').write(b'\xff'*(1<<20))
    boot_ok(lambda c:sum(c)==0); d.say('quit'); d.p.wait(); wreck(F,KS,range(255)); boot_ok(lambda c:c[0]==255)
elif case=='no-chip-a':
    d.chips=['b']; d.start(); h=health(d); print(h[:2]); assert 'NOT WORKING' in h[0] and 'in use' in h[1]; signs(d)
elif case=='live':  # damaged while running: the read fails, repairs itself and signs
    d.start(); d.select(); d.tx(bytes.fromhex('0020008106')+PIN.encode())
    # 1500 bytes: more than the RAM cache takes, so every read comes from flash
    body=os.urandom(1500); up=bytes.fromhex('54020000')+b'\x53\x82'+(1500).to_bytes(2,'big')+body
    _,sw=d.tx(b'\0\xd7\xce\x01\0'+len(up).to_bytes(2,'big')+up); assert sw==0x9000,hex(sw)
    d.say('quit'); d.p.wait(); d.start(); d.select(); d.tx(bytes.fromhex('0020008106')+PIN.encode())
    for i in used(F,KS,255): d.say(f'flip flash {KS+i*S+200} 64 5a')
    o,sw=d.tx(bytes.fromhex('00b10000000006')+bytes.fromhex('5404ce0100000000')); print('certificate read',hex(sw),o==body); c=counts(health(d)); print('after the read',c); assert sw==0x9000 and o==body and c[0]>=5
    for i in used(F,KS,255): d.say(f'flip flash {KS+i*S+200} 64 5a')
    signs(d); c=counts(health(d)); print('after signing',c); 
    d.say(f'flip a {4096*17+5} 1 01'); c2=counts(health(d,True)); print('after --check',c2,'scrub cycles k',d.last); assert c2[0]>=1 and c2[1]>=1 and c2[5]==0; signs(d)
elif case=='lost':  # every copy gone: reported, not guessed
    for p,b in ((F,KS),(A,0),(B,0)): 
        for i in used(p,b,255): 
            if i>=16: edit(p,b+i*S,os.urandom(S))
    d.start(); d.select(); o,sw=d.tx(bytes.fromhex('8054520000')); print('store status',o.hex(),hex(sw)); c=counts(health(d)); print(c); assert c[5]>0
    d.select(); _,p=d.tx(bytes.fromhex('0020008106')+PIN.encode()); _,sw=d.tx(bytes([0x80,0x68,1,0xD5,0,0,3])+b'abc\0\0'); print('PIN',hex(p),'sign',hex(sw)); assert sw!=0x9000
elif case=='firmware':  # one flipped bit in the program: every command is refused
    st=lambda: d.tx(bytes.fromhex('8054640000'))
    d.start(); d.select(); o,sw=st(); print('self-test status',o.hex(),hex(sw)); assert o[:4]==b'\1\1\0\1',o.hex(); d.say('quit'); d.p.wait()
    b=open(F,'rb').read(); at=b.index(b'pico2hsm-imgsig1',0x2000)+16+4+100+1952+3309+500   # past the signature: constant data
    edit(F,at,bytes([b[at]^4])); d.start(); o,sw=st(); print('damaged',hex(at),o.hex(),hex(sw)); assert o[:4]==b'\1\0\x0d\2',o.hex()
    for c in ('00a4040c0be82b0601040181c31f0201','0020008106363438323139','8054480000','00b0000000'): sw=d.tx(bytes.fromhex(c))[1]; print(c[:8],hex(sw)); assert sw==0x6f5f
elif case in ('approve','timeout','update','held'):  # the button, and update mode
    d.start(); d.select(); d.tx(bytes.fromhex('0020008106')+PIN.encode()); d.tx(bytes.fromhex('0020008808')+bytes.fromhex(SO))
    sig=bytes([0x80,0x68,1,0xD5,0,0,3])+b'abc\0\0'; n=lambda: int(d.say('button on').split()[1])
    if case=='approve':
        b=n(); o,sw=d.tx(sig); print('pressed: sign',hex(sw),len(o),'presses',n()-b); assert sw==0x9000 and n()==b+1
        o,sw=d.tx(bytes.fromhex('80546501000001010000')); print('turned off for key 1',o.hex(),hex(sw)); assert (o,sw)==(b'\1',0x9000)
        d.say('button off'); o,sw=d.tx(sig); assert sw==0x9000; print('signs without a press')
    elif case in ('timeout','held'):
        d.say('button held' if case=='held' else 'button off'); o,sw=d.tx(sig); print('stuck down:' if case=='held' else 'nobody presses:',hex(sw),f'after {d.last/150e3:.1f} s'); assert sw==0x6600
    else:
        o,sw=d.tx(bytes.fromhex('80546600000000')); print('update mode',hex(sw)); r=d.say('bootsel'); print(r); assert sw==0x9000 and r=='ok type 2 RAM bytes not zero 0'
elif case.startswith('cut'):  # power cut while a new key is being made and stored
    d.start(); d.select(); d.tx(bytes.fromhex('0020008106')+PIN.encode())
    print(d.say('cut '+case[3:]+' 004602000000045F2901D50000')); d.p.wait()
    d.start(); c=counts(health(d)); print(case,c); assert c[5]==0; signs(d)
    d.select(); d.tx(bytes.fromhex('0020008106')+PIN.encode()); o,sw=d.tx(bytes.fromhex('80546002000000')); print('key 2:',hex(sw),len(o))
print('PASS',case)
