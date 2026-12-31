"""End to end: the real mldsa-ca.py against two emulated devices running the real firmware."""
import importlib.util, os, subprocess, sys, tempfile, shutil, time
EMU=os.environ.get('EMU',os.path.expanduser('~/w/emu')); SRC=os.environ.get('SRC',os.path.expanduser('~/w/src/pico2hsm'))
board=sys.argv[1]; img,pt,size={'pico2':('pico2_4m-LAB-ONLY','pt_4m',4<<20),'rp2354a':('rp2354a_2m-LAB-ONLY','pt_2m',2<<20),'raid':('rp2354a_raid-LAB-ONLY','pt_2m',2<<20)}[board]
spec=importlib.util.spec_from_file_location('ca',f'{SRC}/tools/python/mldsa-ca.py'); ca=importlib.util.module_from_spec(spec); spec.loader.exec_module(ca)
from cryptography import x509
from cryptography.hazmat.primitives import serialization as S, hashes
from cryptography.hazmat.primitives.asymmetric import ec
W=tempfile.mkdtemp(prefix='e2e-'); os.chdir(W); SO='3537363231383830'; PIN='648219'
REL=os.environ.get('REL')   # test this release image, with a storage secret in the fuses, instead of the bench image
def ecc(x):   # the bootrom's code, from pico2hsm's provisioning tool
    m=sys.modules.get('pd')
    if not m: s=importlib.util.spec_from_file_location('pd',f'{SRC}/tools/provision-device.py'); m=sys.modules['pd']=importlib.util.module_from_spec(s); s.loader.exec_module(m)
    return m.ecc_row(x)
def storage_secret():
    ikm,rows=os.urandom(64),{}
    for i in range(32): rows[0x100+i]=ecc(ikm[2*i]<<8|ikm[2*i+1]); rows[0x120+i]=rows[0x100+i]^0xFFFFFF
    return rows
def write_fuses(f,rows): open(f,'w').write('\n'.join(f'{r:x} {v:x}' for r,v in rows.items()))
def image(): import glob; return glob.glob(REL+'/*-unsigned.bin')[0] if REL else os.path.expanduser(f'~/w/out/{img}.bin')
CHIP=os.environ.get('CHIP')!='none'   # the version 3 board has an SE052F; CHIP=none leaves its place empty
def model(sock):   # the firmware's own model of the chip, MODEL=its test binary; it outlives the board's power
    p=subprocess.Popen([os.environ['MODEL'],'--ignored','--exact','secure_chip::se05x::model::serve'],env={**os.environ,'SE05X_SOCKET':sock},stdout=subprocess.DEVNULL)
    import atexit; atexit.register(p.kill)
    while not os.path.exists(sock): assert p.poll() is None; time.sleep(.05)
    return p
class Dev:
    def __init__(s,name,seed):
        s.name=name; s.f=f'{W}/{name}.flash'; s.seed=seed; s.chips=['a','b'] if board=='raid' else []
        for c in s.chips: open(f'{s.f}.{c}','wb').write(b'\xff'*(1<<20))
        s.boots=[]
        subprocess.run([sys.executable,'-I',f'{EMU}/mkflash.py',f'{SRC}/boards/{pt}.json',image(),s.f,str(size)],check=True)
        if REL: write_fuses(s.f+'.fuses',storage_secret())
        s.chip=board=='raid' and CHIP
        if s.chip: s.model=model(s.f+'.sock')
        s.start()
    def start(s):
        s.p=subprocess.Popen([f'{EMU}/hsmsim','-flash',s.f,'-seed',str(s.seed)]+[x for c in s.chips for x in (f'-chip-{c}',f'{s.f}.{c}')]+(['-otp',s.f+'.fuses'] if REL else [])+(['-se05x',s.f+'.sock'] if s.chip else [])+['-uart',s.f+'.uart'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True); print(s.name,s.read(),flush=True)
    def read(s):
        l=s.p.stdout.readline().strip()
        if not l or l.startswith('fail'): raise SystemExit(f'{s.name}: {l}')
        return l
    def say(s,l): s.p.stdin.write(l+'\n'); s.p.stdin.flush(); return s.read()
    def tx(s,a):
        out=b''; s.last=0
        while True:   # an ML-DSA-87 signature comes in two parts
            r=s.say('apdu '+bytes(a).hex()).split(); b=bytes.fromhex(r[2]); s.last+=int(r[1]); out+=b[:-2]
            if b[-2]!=0x61: return out,int.from_bytes(b[-2:],'big')
            a=bytes.fromhex('00C00000000000')
    def off_on(s): s.say('quit'); s.p.wait(); s.start()
    def select(s):
        aid=ca_aid; o,sw=s.tx(bytes([0,0xA4,4,0,len(aid)])+aid+b'\0'); assert sw==0x9000,hex(sw)
ca_aid=bytes.fromhex('E82B0601040181C31F0201')
cur=None
def connect(): cur.select(); return ca.Hsm(cur.tx)
ca.connect=connect; ca.getpass.getpass=lambda p: 'a holder passphrase' if 'assphrase' in p else SO if 'SO' in p else PIN
send=[]   # holders who answer when a board asks for shares
older=False   # let the board make a restore key of the older kind
def answer(p):   # what people type at the tool's questions
    if 'file with a share' not in p: return 'yes'
    if not send: return ''
    n=send.pop(0); argv=sys.argv
    if '.' in n: return n
    sys.argv=['x','reseal','--key',n+'.key','--share',f'share-{n}.sealed','--to','board.pub','--out',n+'.for-board']; ca.main(); sys.argv=argv; return n+'.for-board'
ca.input=answer
def tool(d,*a,refused=False):
    global cur; cur=d; sys.argv=['mldsa-ca.py',*a]; t=time.time()
    try: ca.main(); bad=None
    except SystemExit as e: bad=str(e)
    print(f'  [{d.name}] {" ".join(a)}: {"REFUSED "+bad if bad else "ok"}  last command {getattr(d,'last',0)/1000:.1f}M cycles, {time.time()-t:.1f}s wall',flush=True)
    assert bool(bad)==refused,bad
def init(d):
    d.select(); t=lambda g,v:bytes([g,len(v)])+v
    b=t(0x80,b'\0\1')+t(0x81,PIN.encode())+t(0x82,bytes.fromhex(SO))
    _,sw=d.tx(bytes([0x80,0x50,0,0,len(b)])+b); print(f'  [{d.name}] initialise {sw:04X}'); assert sw==0x9000
if __name__=='__main__':
    A,B=Dev('A',1),Dev('B',2); init(A); init(B)
    h=ca.Hsm(A.tx); A.select(); _,sw=A.tx(bytes([0x80,0x68,1,0xD5,0,0,3])+b'abc\0\0'); print(f'  sign without PIN {sw:04X}'); assert sw!=0x9000
    for n in ('alice','bob','carol'): tool(A,'holder-key','--name',n)
    tool(A,'split','--threshold','2','--shares','3',refused=True)   # shares in clear: not from the approved build
    H=[x for n in ('alice','bob','carol') for x in ('--holder',n+'.pub')]; tool(A,'split','--threshold','2',*H)
    tool(A,'keygen','--key','1','--pub','root.pub'); tool(A,'root','--key','1','--cn','Lab Root','--out','root.pem')
    tool(A,'backup','--key','1','--out','key1.wrapped')
    tool(A,'check','--key','bob.key','--share','share-bob.sealed','--backup','key1.wrapped')
    tool(A,'check','--key','bob.key','--share','share-carol.sealed',refused=True)
    A.off_on(); tool(A,'root','--key','1','--cn','Lab Root','--out','root2.pem')
    tool(B,'import','--key','1','key1.wrapped',refused=True)
    send[:]=['alice']; tool(B,'restore','--board-key','board.pub',refused=True); os.remove('board.pub'); os.rename('alice.for-board','old.for-board')
    send[:]=['share-carol.sealed','old.for-board','carol','carol.for-board','alice']   # not for the board, for its last key, good, twice, good
    tool(B,'restore','--board-key','board.pub'); assert not send
    w=bytearray(open('key1.wrapped','rb').read()); w[-20]^=1; open('bad.wrapped','wb').write(w); tool(B,'import','--key','1','bad.wrapped',refused=True)
    tool(B,'import','--key','1','key1.wrapped'); B.off_on()
    k=ec.generate_private_key(ec.SECP256R1()); csr=x509.CertificateSigningRequestBuilder().subject_name(x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME,'leaf.lab')])).sign(k,hashes.SHA256()); open('leaf.csr','wb').write(csr.public_bytes(S.Encoding.PEM))
    tool(B,'issue','--key','1','--ca','root.pem','--csr','leaf.csr','--out','leaf.pem')
    R=x509.load_pem_x509_certificate(open('root.pem','rb').read()); L=x509.load_pem_x509_certificate(open('leaf.pem','rb').read())
    R.verify_directly_issued_by(R); L.verify_directly_issued_by(R); print('root made on A and leaf signed on B both verify')
    tool(B,'csr','--key','1','--cn','Issuing CA','--out','i.csr'); tool(B,'intermediate','--key','1','--ca','root.pem','--csr','i.csr','--out','i.pem')
    tool(B,'crl','--key','1','--ca','root.pem','--revoke','leaf.pem','--out','r.crl')
    I=x509.load_pem_x509_certificate(open('i.pem','rb').read()); I.verify_directly_issued_by(R); C=x509.load_pem_x509_crl(open('r.crl','rb').read()); assert C.is_signature_valid(R.public_key()) and len(C)==1; print('intermediate CA and CRL verify')
    tool(B,'keygen','--key','2','--pub','b2.pub'); assert open('b2.pub','rb').read()!=open('root.pub','rb').read()
    # The other kinds of key: used on A, backed up, and used on B.
    for k,a in enumerate(('ml-dsa-65','ml-kem-768','ml-kem-1024'),4):
        tool(A,'keygen','--key',str(k),'--algorithm',a,'--pub',f'{a}.pub'); tool(A,'backup','--key',str(k),'--out',f'{a}.wrapped'); tool(B,'import','--key',str(k),f'{a}.wrapped')
        pub=S.load_pem_public_key(open(f'{a}.pub','rb').read())
        if 'kem' in a:
            ss,ct=pub.encapsulate(); open('ct','wb').write(ct)
            for d in (A,B): tool(d,'decapsulate','--key',str(k),'--ciphertext','ct','--out',f'{a}.{d.name}'); assert open(f'{a}.{d.name}','rb').read()==ss
            tool(B,'issue','--key','1','--ca','root.pem','--public-key',f'{a}.pub','--cn',a,'--out',f'{a}.pem'); x509.load_pem_x509_certificate(open(f'{a}.pem','rb').read()).verify_directly_issued_by(R)
        else:
            tool(B,'csr','--key',str(k),'--cn','65','--out','65.csr'); q=x509.load_pem_x509_csr(open('65.csr','rb').read()); assert q.is_signature_valid and q.public_key()==pub
    print('ML-DSA-65 and both ML-KEM keys work on A and, from the backup, on B')
    if '-uart' in A.p.args:
        import re; log=''.join(open(d.f+'.uart',errors='replace').read() for d in (A,B) if os.path.exists(d.f+'.uart')); m=[int(x) for x in re.findall(r'high water: (\d+)',log)]; print('stack high water',max(m) if m else 'not logged')
    for d in (A,B): d.say('quit')
    seedless=open(A.f,'rb').read(); print('PASS',W)
