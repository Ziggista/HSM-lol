"""Start version 3's real images, as published, in the patched rp2350sim:
report, INITIALIZE, a key, a signature, a restart; and each card answers or not.
  start.py IMAGES RESULTS.json [NAME...]
IMAGES: what `tools/modules.py build` made.  SRC: the firmware source.  HSMSIM: the
simulator, built as mldsa-firmware/README.md says (from its Go module: GOWORK=off)."""
import concurrent.futures, importlib.util, io, json, os, pathlib, subprocess, sys, tempfile, time, zipfile
from cryptography.hazmat.primitives.asymmetric import mldsa
EMU=pathlib.Path(__file__).resolve().parent; SRC=pathlib.Path(os.environ['SRC']); SIM=os.environ.get('HSMSIM',str(EMU/'hsmsim'))
def load(n,p): s=importlib.util.spec_from_file_location(n,p); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
rel=load('rel',SRC/'tools/sign-release.py'); prov=load('prov',SRC/'tools/provision-device.py'); ca=load('ca',SRC/'tools/python/mldsa-ca.py')
images=pathlib.Path(sys.argv[1]); index=json.load(open(images/'index.json')) if (images/'index.json').exists() else {'builds':[]}
CODES={'mldsa':1,'rsa':2,'piv':3,'openpgp':4,'curve25519':5,'approved':16,'deprecated':17}
def run(b):
    chosen=set(b['modules'])
    with tempfile.TemporaryDirectory() as t:
        t=pathlib.Path(t); z=zipfile.ZipFile(images/b['file'])
        flat=rel.uf2_flat(z.read('2-firmware.uf2')) if b['kind']=='bench' else z.read('pico2hsm-rp2354a_raid-unsigned.bin')
        (t/'i.bin').write_bytes(flat); f=str(t/'d.flash')
        subprocess.run([sys.executable,'-I',f'{EMU}/mkflash.py',str(SRC/'boards/pt_2m.json'),str(t/'i.bin'),f,str(2<<20)],check=True)
        for c in 'ab': open(f'{f}.{c}','wb').write(b'\xff'*(1<<20))
        cmd=[SIM,'-flash',f,'-seed','7','-chip-a',f+'.a','-chip-b',f+'.b']
        if b['kind']=='release':
            ikm=os.urandom(64); rows={}
            for i in range(32): rows[0x100+i]=prov.ecc_row(ikm[2*i]<<8|ikm[2*i+1]); rows[0x120+i]=rows[0x100+i]^0xFFFFFF
            open(f+'.fuses','w').write('\n'.join(f'{r:x} {v:x}' for r,v in rows.items())); cmd+=['-otp',f+'.fuses']
        p=None
        def start():
            nonlocal p; p=subprocess.Popen(cmd,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True); l=p.stdout.readline(); assert l.startswith('booted'),l
        def tx(a):
            p.stdin.write('apdu '+bytes(a).hex()+'\n'); p.stdin.flush(); l=p.stdout.readline(); assert l.startswith('ok'),l
            r=bytes.fromhex(l.split()[2])
            if r[-2]==0x61: more,sw=tx(bytes.fromhex('00C00000000000')); return r[:-2]+more,sw
            return r[:-2],int.from_bytes(r[-2:],'big')
        def sel(aid): return tx(bytes([0,0xA4,4,0,len(aid)])+aid+b'\0')[1]
        HSM=bytes.fromhex('E82B0601040181C31F0201')
        def ok(a): r,sw=tx(a); assert sw==0x9000,f'{bytes(a[:4]).hex()} {sw:04X}'; return r
        def quit(): p.stdin.write('quit\n'); p.stdin.flush(); p.wait()
        start(); n=0
        try:
            assert sel(HSM)==0x9000; r=ok(bytes([0x80,0x54,0x6B,0,0])); fl=dict(zip(r[1::2],r[2::2]))
            assert {k for k,c in CODES.items() if fl[c]&1}==chosen|{'mldsa'},r.hex(); n+=1
            assert (sel(bytes.fromhex('A000000308000010000100'))==0x9000)==('piv' in chosen); n+=1
            assert (sel(bytes.fromhex('D27600012401'))==0x9000)==('openpgp' in chosen); n+=1
            assert sel(HSM)==0x9000
            tl=lambda g,v:bytes([g,len(v)])+v; d=tl(0x80,b'\0\1')+tl(0x81,b'648219')+tl(0x82,bytes.fromhex('3537363231383830'))
            ok(bytes([0x80,0x50,0,0,len(d)])+d); n+=1
            pin=bytes([0,0x20,0,0x81,6])+b'648219'; ok(pin)
            pub=ok(bytes([0,0x46,1,0,0,0,4,0x5F,0x29,1,0xD8,0,0]))[-2592:]
            def sign():
                s=ok(bytes([0x80,0x68,1,0xD8,0,0,3])+b'abc\0\0'); mldsa.MLDSA87PublicKey.from_public_bytes(pub).verify(s,b'abc')
            sign(); n+=1; quit(); start(); sel(HSM); ok(pin); sign(); n+=1
            r=ok(bytes([0x80,0x54,0x6B,0,0])); assert dict(zip(r[1::2],r[2::2]))[1]==3; n+=1
            quit()
        finally: p.kill()
    return n
if __name__=='__main__':
    jobs=[b for b in index['builds'] if b['board']=='v3'] if len(sys.argv)<4 else [dict(file=f'hsm-v3-{x}.zip',kind=x.split('-')[0],modules=[m for m in x.split('-')[1:] if m!='base']) for x in sys.argv[3:]]
    out={}
    def one(b):
        t=time.time()
        try: r=run(b)
        except Exception as e: r=f'{type(e).__name__}: {e}'
        print(b['file'],r,f'{time.time()-t:.0f}s',flush=True); return b['file'],r
    with concurrent.futures.ThreadPoolExecutor(3) as ex: out=dict(ex.map(one,jobs))
    json.dump(out,open(sys.argv[2],'w'),indent=1); bad=[k for k,v in out.items() if not isinstance(v,int)]; print(len(out)-len(bad),'started,',len(bad),'failed'); sys.exit(bool(bad))
