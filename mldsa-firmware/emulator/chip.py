"""The secure chip: real firmware, real I2C block, against the firmware's own model of the SE052F.  chip.py [silent]"""
import sys,os; case=sys.argv[1] if len(sys.argv)>1 else ''; sys.argv=['x','raid']
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); from e2e import *
SOB=bytes.fromhex(SO); P=PIN.encode(); N=b'135792'
def go(d,want,a):
    r,sw=d.tx(a); assert sw==want,f'{bytes(a).hex()}: {sw:04X}, not {want:04X}'; return r
cmd=lambda i,p1,p2,b=b'':bytes([0,i,p1,p2])+(bytes([len(b)])+b if b else b'')
user=lambda d,p,w=0x9000: go(d,w,cmd(0x20,0,0x81,p)); so=lambda d,w=0x9000: go(d,w,cmd(0x20,0,0x88,SOB))
gen=lambda d: go(d,0x9000,cmd(0x46,1,0,bytes([0x5F,0x29,1,0xD5]))[:-0 or None]+b'\0' if 0 else bytes([0,0x46,1,0,0,0,4,0x5F,0x29,1,0xD5,0,0]))
sign=lambda d,w=0x9000: go(d,w,bytes([0x80,0x68,1,0xD5,0,0,3])+b'abc\0\0')
mode=lambda d: tuple(go(d,0x9000,bytes([0x80,0x54,0x6A,0,0]))[:3])
room=lambda d:(lambda r:(int.from_bytes(r[3:5],'big'),int.from_bytes(r[5:],'big')))(go(d,0x9000,bytes([0x80,0x54,0x6A,0,0])))
puk=lambda d,so=SOB: go(d,0x6A80,cmd(0x50,0,0,bytes([0x82,8])+so+bytes([0x81,6])+P+bytes([0x93,8])+b'12345678'))
again=lambda d:(d.off_on(),d.select())
d=Dev('C',3); d.select()
ours=1 if REL else 0   # the bench build must leave the chip its published keys
m=mode(d); print('new board',m); assert m==(1,1,0)
puk(d); assert mode(d)==(1,1,0); print('a set-up with a PUK is refused and changes nothing')
init(d); m=mode(d); print('set up',m); assert m==(2,1,ours)
for _ in range(6): puk(d,b'\1'*8)
r=room(d); print('PINs set, memory left',r); assert r[0]==2
user(d,P); gen(d); sign(d); print('login, key and signature ok; last command',d.last/1000,'M cycles')
again(d); sign(d,0x6982); t=user(d,P); print('login',d.last/150000,'s'); sign(d)
go(d,0x9000,cmd(0x24,0,0x81,P+N)); print('PIN change',d.last/150000,'s')
again(d); user(d,P,0x63C2); user(d,N); sign(d); print('changed PIN holds after power off')
for w in (0x63C2,0x63C1,0x6983): user(d,P,w)
again(d); user(d,N,0x6983); so(d); go(d,0x6985,cmd(0x2C,0,0x81)); go(d,0x9000,cmd(0x2C,2,0x81,P)); again(d); user(d,P); sign(d); print('blocked, unblocked by the officer')
d.say('quit'); d.p.wait(); old=d.chip; d.chip=False; d.start(); d.select(); m=mode(d); print('chip gone',m); assert m==(3,0,0)
for _ in range(6): user(d,P,0x6400); so(d,0x6400)
d.say('quit'); d.p.wait(); d.chip=old; d.start(); d.select(); user(d,P); sign(d); print('chip back: no attempt was lost')
go(d,0x9000,cmd(0x50,0,0,bytes([0x82,8])+SOB+bytes([0x81,6])+N)); again(d); user(d,N); print('set up again')
for us in (250000,1000000,1200000,1300000,1360000):   # the power goes during a PIN change; the chip is told nothing
    d.select(); d.say(f'cut {us} '+cmd(0x24,0,0x81,N+P).hex()); d.p.wait(); d.start(); d.select()
    got=[p for p in (N,P) if d.tx(cmd(0x20,0,0x81,p))[1]==0x9000]; assert len(got)==1,got; print('cut at',us,'us: the',['new','old'][got[0]==N],'PIN holds')
    user(d,got[0]); d.select()
    if got[0]==P: go(d,0x9000,cmd(0x24,0,0x81,P+N))
if not REL: print('uart:',[l for l in open(d.f+'.uart',errors='replace') if 'secure chip' in l][:1])
d.say('quit'); print('CHIP PASS')
