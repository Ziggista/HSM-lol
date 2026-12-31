"""Stand-in 3D parts (VRML, mm in, 0.1 inch out) for the 'Large' renders."""
import math,os,sys
from PIL import Image,ImageDraw,ImageFont
O=sys.argv[1]; os.makedirs(O,exist_ok=True)
F='/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf'
def mat(c,sp=.15,tr=0): return c,sp,tr
BLK=mat((.10,.10,.11)); DK=mat((.05,.05,.06)); MET=mat((.72,.72,.74),.7); GOLD=mat((.83,.68,.30),.6)
WHT=mat((.93,.93,.90)); PAPER=mat((.98,.98,.96),.05); INK=mat((.04,.04,.05),0); LEG=mat((.62,.62,.62),0)
YEL=mat((.95,.80,.12)); MILK=mat((.80,.80,.78)); BLUE=mat((.03,.16,.38)); GLASS=mat((.01,.01,.012),.05); LIT=mat((.75,.93,1.0),0); BRASS=mat((.80,.66,.36),.6)
class M:
    def __init__(s): s.f={}
    def add(s,m,pts,faces): s.f.setdefault(m,[]).append((pts,faces))
    def frus(s,m,lo,hi,z0,z1):
        (a,b,c,d),(e,f,g,h)=lo,hi
        s.add(m,[(a,b,z0),(c,b,z0),(c,d,z0),(a,d,z0),(e,f,z1),(g,f,z1),(g,h,z1),(e,h,z1)],
          [(3,2,1,0),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)])
    def box(s,m,x0,y0,z0,x1,y1,z1): s.frus(m,(x0,y0,x1,y1),(x0,y0,x1,y1),z0,z1)
    def cyl(s,m,x,y,r,z0,z1,n=48,r2=None):
        r2=r if r2 is None else r2
        p=[(x+q*math.cos(2*math.pi*i/n),y+q*math.sin(2*math.pi*i/n),z) for q,z in((r,z0),(r2,z1)) for i in range(n)]
        s.add(m,p,[tuple(range(n-1,-1,-1)),tuple(range(n,2*n))]+[(i,(i+1)%n,n+(i+1)%n,n+i) for i in range(n)])
    def text(s,m,t,cx,cy,z,h,maxw=99,ang=0,px=56):
        f=ImageFont.truetype(F,px*2); b=f.getbbox(t); im=Image.new('1',(b[2]-b[0]+2,b[3]-b[1]+2)); ImageDraw.Draw(im).text((1-b[0],1-b[1]),t,1,font=f)
        W,H=im.size; k=min(h/(px*1.46),maxw/W); pts=[];fa=[]
        for r in range(H):
            c=0
            while c<W:
                if im.getpixel((c,r)):
                    e=c
                    while e<W and im.getpixel((e,r)): e+=1
                    q=[((c-W/2)*k,(H/2-r-1)*k),((e-W/2)*k,(H/2-r-1)*k),((e-W/2)*k,(H/2-r)*k),((c-W/2)*k,(H/2-r)*k)]
                    ca,sa=math.cos(ang),math.sin(ang); n=len(pts)
                    pts+=[(cx+x*ca-y*sa,cy+x*sa+y*ca,z) for x,y in q]; fa.append((n,n+1,n+2,n+3)); c=e
                else: c+=1
        s.add(m,pts,fa)
    def save(s,name):
        o=['#VRML V2.0 utf8']; u=1/2.54
        for (c,sp,tr),L in s.f.items():
            P=[];X=[]
            for p,f in L:
                n=len(P);P+=p;X+=[[i+n for i in q] for q in f]
            o.append('Shape { appearance Appearance { material Material { diffuseColor %.3f %.3f %.3f specularColor %.2f %.2f %.2f ambientIntensity 0.3 shininess %.2f transparency %.2f } } geometry IndexedFaceSet { solid FALSE creaseAngle 0.1 coord Coordinate { point [%s] } coordIndex [%s] } }'%(*c,sp,sp,sp,.3,tr,','.join('%.4f %.4f %.4f'%tuple(v*u for v in p) for p in P),','.join(' '.join(map(str,f))+' -1' for f in X)))
        open(f'{O}/{name}.wrl','w').write('\n'.join(o))
def qfn(name,w,h,ht,sides,pitch,n,label,pin=.25):
    m=M(); m.box(BLK,-w/2,-h/2,.03,w/2,h/2,ht); m.cyl(LEG,-w/2+.75,h/2-.75,.28,ht,ht+.01,24)
    for i in range(n):
        t=(i-(n-1)/2)*pitch
        for sx in(-1,1): m.box(MET,sx*w/2-.02,t-pin/2,0,sx*w/2+.02,t+pin/2,.25)
        if sides==4:
            for sy in(-1,1): m.box(MET,t-pin/2,sy*h/2-.02,0,t+pin/2,sy*h/2+.02,.25)
    for j,(t,s) in enumerate(label): m.text(LEG,t,0,(len(label)/2-.5-j)*s*1.35,ht+.01,s,w-1.2)
    m.save(name)
qfn('U6',4,4,.85,4,.5,5,[('SE052F',.7)]); qfn('U7',8,6,.8,2,1.27,4,[('W25Q512',.95),('64 MB',.95)],.4); qfn('W72U1',7,7,.85,4,.5,12,[('NXP',.9),('MCX W72',.9)])
m=M(); m.box(BLK,-1,-.8,0,1,.8,1); m.box(MET,-1.01,-.81,0,-.6,.81,1.01); m.box(MET,.6,-.81,0,1.01,.81,1.01); m.save('L1')
# USB-C shell, mouth at model -y
m=M(); hw,hh,z=4.47,1.63,1.63; n=10
def ring(w,h,y): 
    r=h; return [(sx*(w-r)+r*math.cos(a),y,z+r*math.sin(a)) for sx,a0 in((1,-math.pi/2),(-1,math.pi/2)) for a in[a0+math.pi*i/n for i in range(n+1)]]
A,B,C,D=ring(hw,hh,-3.65),ring(hw,hh,3.65),ring(hw-.28,hh-.28,-3.65),ring(hw-.28,hh-.28,2.5); k=len(A)
m.add(MET,A+B+C,[(k+i,k+(i+1)%k,(i+1)%k,i) for i in range(k)]+[(i,(i+1)%k,2*k+(i+1)%k,2*k+i) for i in range(k)]+[tuple(range(k,2*k))])
m.add(DK,C+D,[(i,(i+1)%k,k+(i+1)%k,k+i) for i in range(k)]+[tuple(range(k,2*k))]); m.box(DK,-3.3,-3.2,z-.35,3.3,2.5,z+.35)
m.save('USBC')
# RJ45 jack 54602: x -3.205..12.095, y(model) 3.77..-13.97, 12.7 high, mouth at -y
GRY=mat((.2,.2,.21)); m=M(); x0,x1,yb,yf,H=-3.205,12.095,3.77,-13.97,12.7; cx=(x0+x1)/2; a,b=cx-5.95,cx+5.95
m.box(GRY,x0,yf+11,0,x1,yb,H); m.box(GRY,x0,yf,0,a,yf+11,H); m.box(GRY,b,yf,0,x1,yf+11,H)
m.box(GRY,a,yf,9.7,b,yf+11,H); m.box(GRY,a,yf,0,cx-3.1,yf+11,2.9); m.box(GRY,cx+3.1,yf,0,b,yf+11,2.9); m.box(GRY,cx-3.1,yf,0,cx+3.1,yf+11,1.3)
for i in range(8):
    x=cx+(i-3.5)*1.02; m.add(GOLD,[(x-.2,yf+2,9.6),(x+.2,yf+2,9.6),(x+.2,yf+9.5,6.4),(x-.2,yf+9.5,6.4)],[(0,1,2,3)])
m.save('RJ45')
m=M(); m.box(MET,-2.1,-1.4,0,2.1,1.4,1.4); m.cyl(BLK,0,0,.8,1.4,1.9,32); m.save('KMR2')
m=M(); m.cyl(MET,0,0,10,.0,3.2,96); m.cyl(MET,0,0,9.2,3.2,3.25,96); m.text(LEG,'+',0,5.2,3.27,4.6); m.save('CELL')
m=M(); m.cyl(BRASS,0,0,2.5,0,11,6); m.cyl(MET,0,0,2.3,12.6,14,32); m.cyl(DK,0,0,1.2,13.95,14.02,6); m.save('SPACER11')
# MX switch with keycap; board top z=0
keys='0 A B C ENTER 1 2 3 D DOWN 4 5 6 E UP 7 8 9 F BACK APPROVE'.split()
def switch(m):
    m.frus(DK,(-7,-7,7,7),(-7,-7,7,7),0,5); m.box(DK,-7.8,-7.8,5,7.8,7.8,6); m.frus(MILK,(-7,-7,7,7),(-5.3,-5,5.3,6),6,11.6)
    m.box(YEL,-3.4,-2.6,11.5,3.4,2.6,12); m.box(YEL,-2,-.6,12,2,.6,15.2); m.box(YEL,-.6,-2,12,.6,2,15.2)
for i,k in enumerate(keys,1):
    m=M(); switch(m); z0,z1=8.6,17.2
    lo=(-9.05,-9.05,9.05,9.05); hi=(-7.3,-7.1,7.3,7.5)
    m.frus(WHT,lo,hi,z0,z1); m.box(PAPER,-6.7,-6.5,z1,6.7,6.9,z1+.15)
    m.text(INK,k,0,.2,z1+.17,7.5 if len(k)==1 else 3.4,11.8); m.save(f'KEY{i}')
m=M(); switch(m); m.save('SWITCH')
# 1.3in OLED module plugged into the 1x4 socket: pin 1 at 0,0, pins along +x; model z of module board = 11
m=M(); cx=3.81; w=35.4; t=2.0; h=33.5; z=11
m.box(BLUE,cx-w/2,t-h,z,cx+w/2,t,z+1.2); m.box(BLK,-1.27,-1.27,8.5,8.89,1.27,z)
for i in range(4): m.box(GOLD,i*2.54-.32,-.32,5,i*2.54+.32,.32,z+2.2); m.cyl(MET,i*2.54,0,.85,z+1.2,z+1.7,20,.4)
gy=t-5.0; m.box(GLASS,cx-17.25,gy-23,z+1.2,cx+17.25,gy,z+2.7)
for sx in(-1,1):
    for yy in(t-2.3,t-h+2.3): m.cyl(MET,cx+sx*15.2,yy,1.9,z+1.2,z+1.23,32); m.cyl(DK,cx+sx*15.2,yy,1.3,z+1.23,z+1.25,32)
top=gy-2.2
for j,(tx,hh) in enumerate([('SIGN SUB CA?',3.6),('0O 1I 8B',3.6),('PRESS APPROVE',3.6)]): m.text(LIT,tx,cx,top-2.2-j*4.9,z+2.72,hh,28)
m.save('OLED')

m=M(); m.text(LEG,'STM32',0,1.2,1.62,1.7); m.text(LEG,'U5A5RJT6Q',0,-1.2,1.62,1.3,8); m.save('U1TXT')
