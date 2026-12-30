"""The published production image, signed for one board and with that board's fuses set, under the emulator.
usage: prod.py RELEASE_DIR (PICOTOOL set).  The emulator checks no signature at boot; picotool does, in sign-release.py."""
import os, sys, subprocess, builtins, io, contextlib, hashlib
rel=os.path.abspath(sys.argv[1]); sys.argv=['e2e','raid']
import e2e; from e2e import *
spec=importlib.util.spec_from_file_location('sr',f'{SRC}/tools/sign-release.py'); sr=importlib.util.module_from_spec(spec); spec.loader.exec_module(sr)
def sr_run(*a):
    r=subprocess.run([sys.executable,f'{SRC}/tools/sign-release.py',*a],capture_output=True,text=True); assert r.returncode==0,r.stderr; return r.stdout
sr_run('new-board','demo','--out','own')
for k in '01': print(sr_run('sign','--release',rel,'--board','own/board.json','--key',f'own/key{k}.pem','--out','signed').splitlines()[0])
B=json=__import__('json').load(open('own/board.json'))['bootkeys']
def flat(n): return sr.uf2_flat(open(f'signed/{n}.uf2','rb').read())
def flash(k,old=None):   # layout signed with the working key, image with key k
    f=bytearray(old or b'\xff'*size); t=flat('flash-layout-demo-key0'); i=flat(f'pico2hsm-demo-key{k}')
    f[0x2000:0xD8000]=b'\xff'*(0xD8000-0x2000); f[0x2000:0x2000+len(i)]=i
    if not old: f[:len(t)]=t
    return bytes(f)
rows={}
for k,h in enumerate(B):
    b=bytes.fromhex(h)
    for i in range(16): rows[0x80+16*k+i]=ecc(b[2*i]|b[2*i+1]<<8)
rows.update(storage_secret())
for r in (0x4B,0x4C,0x4D): rows[r]=0x0C03
for r in range(0x40,0x48): rows[r]=1
class Board(Dev):
    def __init__(s):
        s.name,s.f,s.seed,s.chips,s.chip='P',W+'/P.flash',5,['a','b'],False
        for c in s.chips: open(f'{s.f}.{c}','wb').write(b'\xff'*(1<<20))
        open(s.f,'wb').write(flash(0)); open(W+'/fuses','w').write('\n'.join(f'{r:x} {v:x}' for r,v in rows.items())); s.start()
    def start(s):
        s.p=subprocess.Popen([f'{EMU}/hsmsim','-otp',W+'/fuses','-flash',s.f,'-seed','5','-chip-a',s.f+'.a','-chip-b',s.f+'.b'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True); print(s.name,s.read()[:60],flush=True)
def out(d,*a,**k):
    b=io.StringIO()
    with contextlib.redirect_stdout(b): tool(d,*a,**k)
    print(b.getvalue().rstrip()); return b.getvalue()
def flags(): return [int(l.split()[1],16) for l in open(W+'/fuses') if l.split()[0] in ('04b','04c','04d')]
d=Board(); s=out(d,'status'); assert 'passed' in s and 'signature: good' in s and 'approved mode: yes' in s
s=out(d,'boot-keys'); assert 'secure boot: on' in s and 'key 0 (working): in use, '+B[0]+', signed the running' in s and 'rollback version: 1' in s and 'TEST' not in s
init(d); out(d,'keygen','--key','1','--pub','p'); out(d,'root','--key','1','--cn','Lab Root','--out','r.pem')
typed=[B[0][:8]]; ca.input=lambda p='': typed[0]
s=out(d,'retire-boot-key','0',refused=True); assert '6985' in s
d.say('quit'); d.p.wait(); assert flags()==[0x0C03]*3
new=flash(1,open(d.f,'rb').read()); open(d.f,'wb').write(new); print('update signed with the spare installed'); d.start()
s=out(d,'boot-keys'); assert 'key 1 (spare): in use, '+B[1]+', signed the running' in s
typed[0]=B[1][:8]; s=out(d,'retire-boot-key','1',refused=True); assert '6985' in s
typed[0]=B[0][:8]; d.say('button off'); s=out(d,'retire-boot-key','0',refused=True) if '--slow' in sys.argv else ''; d.say('button on')
s=out(d,'retire-boot-key','0'); assert 'key 0 (working): retired' in s
d.say('quit'); d.p.wait(); assert flags()==[0x0D03]*3,flags(); d.start()
s=out(d,'boot-keys'); assert 'key 0 (working): retired' in s and 'key 1 (spare): in use' in s
out(d,'root','--key','1','--cn','Lab Root','--out','r2.pem'); x509.load_pem_x509_certificate(open('r2.pem','rb').read()).verify_directly_issued_by(x509.load_pem_x509_certificate(open('r.pem','rb').read()))
d.say('quit'); print('PASS production image',W)
