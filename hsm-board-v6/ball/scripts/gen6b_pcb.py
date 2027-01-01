import os; SEEDS=[int(z) for z in os.environ.get('SEEDS','1013').split(',')]   # 1013 wires everything; try others after moving parts
"""Family 6 board, step 2: tracks, planes, vias and labels. Runs in the KiCad 9 container after gen6_place.py. Positions in mm from the lower left corner, y up."""
import sys,math,subprocess; sys.path.insert(0,'tools')
import pcbnew,numpy as np
import design5c
from design6b import V18,MX,MY, P,V as V3,G,W,H,HOLES,ISLAND
F,B=pcbnew.F_Cu,pcbnew.B_Cu; mm=pcbnew.FromMM; T=pcbnew.ToMM; X0,Y0=40.0,110.0; OFF=[0,0]
XY=lambda x,y:pcbnew.VECTOR2I(mm(round(X0+x,4)),mm(round(Y0-y,4)))
b=pcbnew.LoadBoard('v6/HSM6B.kicad_pcb'); at=lambda p:(T(p.x)-X0,Y0-T(p.y))
tracks=[];vias=[];TW,CL,VD=.10,.10,.45
def nn(n): return n if n in(V3,G) else '/'+n
def tr(n,pts,w=.25,l=F):
    pts=[(p[0]+OFF[0],p[1]+OFF[1]) for p in pts]
    for a,c in zip(pts,pts[1:]):
        if math.dist(a,c)<1e-6: continue
        t=pcbnew.PCB_TRACK(b); t.SetStart(XY(*a)); t.SetEnd(XY(*c)); t.SetWidth(mm(w)); t.SetLayer(l); t.SetNet(b.FindNet(nn(n))); b.Add(t); tracks.append((nn(n),l,a,c,w))
def via(n,x,y,dr=.2):
    x+=OFF[0]; y+=OFF[1]
    v=pcbnew.PCB_VIA(b); v.SetPosition(XY(x,y)); v.SetWidth(mm(VD)); v.SetDrill(mm(dr)); v.SetNet(b.FindNet(nn(n))); b.Add(v); vias.append((nn(n),x,y))
pads=[]  # net, x0,y0,x1,y1, front?, through?, ref, number, centre
for f in b.GetFootprints():
    for p in f.Pads():
        bb=p.GetEffectivePolygon(F).BBox() if p.IsOnLayer(F) else p.GetBoundingBox(); x0,y0=at(bb.GetOrigin()); x1,y1=at(bb.GetEnd()); th=p.GetDrillSize().x>0
        if not th and not p.IsOnLayer(F): continue
        net=p.GetNetname() if p.GetNetCode() else f'*{len(pads)}'
        pads.append((net,min(x0,x1),min(y0,y1),max(x0,x1),max(y0,y1),True,th,f.GetReference(),p.GetNumber(),at(p.GetPosition()),(x1-x0)/2 if p.GetShape()==pcbnew.PAD_SHAPE_CIRCLE else 0))
pads.sort(key=lambda p:(p[7],p[8],p[9]))   # the same order every run, so the wiring comes out the same
def pad(r,n): q=[p[9] for p in pads if p[7]==r and p[8]==str(n)][0]; return (q[0]-OFF[0],q[1]-OFF[1])
u=lambda n:pad('U1',n)
A=(P['U1'][5],P['U1'][6])
def cap(ref): return pad(ref,1)
# --- main chip. Every supply ball drops to its plane through a hole between four balls. Balls of one supply share a hole where they can
B0={p[8]:p for p in pads if p[7]=='U1'}; W18='/'+V18; VC='/VCORE'; used={}; out_=[]
ISL18=(54.9,15.0,69.4,31.95)     # 1.8 V island in the power layer
cz=(57.2,31.7,64.8,38.1); strip=(49.0,34.9,57.6,37.0)     # core supply on the back: under the chip, and across to the coil
def site(k,s): x,y=B0[k][9]; return (round(x+s[0]*.4,3),round(y+s[1]*.4,3))
pw=[k for k in B0 if B0[k][0] in(V3,G,W18,VC)]
def okay(k,z):
    n=B0[k][0]
    if n==V3 and ISL18[0]-.4<z[0]<ISL18[2]+.4 and z[1]<ISL18[3]+.35: return False
    if n==W18 and z[1]>ISL18[3]-.2: return False
    if n==VC and not(cz[0]+.3<z[0]<cz[2]-.3 and cz[1]+.3<z[1]<cz[3]-.3) and not(strip[0]<z[0]<strip[2] and strip[1]+.2<z[1]<strip[3]-.2): return False
    return abs(z[0]-MX)<5.7 and abs(z[1]-MY)<5.7
for k in sorted(pw,key=lambda k:sum(okay(k,site(k,s)) for s in((1,1),(1,-1),(-1,1),(-1,-1)))):
    ox,oy=B0[k][9]; ux,uy=ox-MX,oy-MY
    if max(abs(ux),abs(uy))>5.5 and not(uy>5.5 and ox>61.5) and (k=='R15' or not(abs(ux)>5.5 and abs(uy)>5.5)):   # a ball in the outer ring goes straight out, so both lanes beside it stay free
        z=(round(ox+math.copysign(.62,ux),3),oy) if abs(ux)>5.5 and k!='R15' else (ox,round(oy+math.copysign(.62,uy),3)); n=B0[k][0]
        if n!=VC and not(n==V3 and ISL18[0]-.4<z[0]<ISL18[2]+.4 and z[1]<ISL18[3]+.35) and not(n==W18 and z[1]>ISL18[3]-.35) and all(math.hypot(max(p[1]-z[0],0,z[0]-p[3]),max(p[2]-z[1],0,z[1]-p[4]))>=(.225 if p[0]==n else .33) for p in pads if p[7]!='U1'):
            used[z]=n; via(n.lstrip('/'),*z); tr(n.lstrip('/'),[(ox,oy),z],.2); out_.append(k); continue
    c_=[site(k,s) for s in((1,1),(1,-1),(-1,1),(-1,-1))]; c_=[z for z in c_ if okay(k,z) and used.get(z,B0[k][0])==B0[k][0]]
    if not c_: print('NO HOLE',k,B0[k][0]); continue
    z=min(c_,key=lambda z:(z not in used,sum(1 for m in B0 if B0[m][0] not in(V3,G,W18,VC) and B0[m][0][0]=='/' and math.dist(B0[m][9],z)<.7),math.dist(z,(MX,MY))))
    if z not in used: used[z]=B0[k][0]; via(B0[k][0].lstrip('/'),*z)
    tr(B0[k][0].lstrip('/'),[B0[k][9],z],.2)
print('supply balls',len(pw),'holes',len(used),'straight out',out_,[k for k in pw if k not in out_ and max(abs(B0[k][9][0]-MX),abs(B0[k][9][1]-MY))>5.5])
# --- the chip's own switching regulator
g1,h1=pad('U1','G1'),pad('U1','H1'); l1,l2=pad('L2',1),pad('L2',2); q1=pad('C52',1); q3=pad('C53',1)
tr('SW12',[g1,(54.75,g1[1])],.3); tr('SW12',[(54.75,g1[1]),(53.2,35.9),l1],.6); tr('SW12',[(53.0,35.95),q1],.3)
tr(V3,[h1,(54.7,h1[1]),(54.2,q3[1]),q3],.3)
for ref in('C54','C55'): tr('VCORE',[pad(ref,1),l2],.8)
for x,y in((48.3,35.3),(48.3,37.1),(49.1,38.0),(49.1,34.4)): via('VCORE',x,y); tr('VCORE',[l2,(x,y)],.4); tr('VCORE',[(x,y),(49.8,36.0)],.5,B)
def far(ref,pts):
    a=pad(ref,1); via('VCORE',*pts[0]); tr('VCORE',[a,pts[0]],.3); tr('VCORE',pts,.4,B)
far('C11',[(53.9,30.9),(57.5,32.0)]); far('C12',[(68.6,40.3),(67.4,39.1),(64.5,37.6)]); far('C37',[(56.0,23.9),(57.6,25.5),(57.6,32.0)]); far('C35',[(60.4,41.95),(60.4,37.8)])
BK=lambda *q:tr('VCORE',list(q),.15,B)   # a fixed net of back tracks between the holes joins every core-supply ball; the pour adds to it
tr('VCORE',[(49.8,36.0),(50.1,35.7),(56.6,35.7)],.5,B); BK((56.6,35.7),(57.0,36.1),(59.4,36.1),(59.8,36.5),(60.2,36.9),(61.0,36.9),(61.4,37.3),(61.8,36.9),(62.6,36.9),(63.0,36.5))
BK((59.8,36.5),(60.2,36.1),(60.2,35.3),(60.6,34.9),(61.0,34.5),(61.4,34.1)); BK((60.2,36.1),(61.0,36.1),(61.4,35.7)); BK((60.6,34.9),(60.2,34.5),(60.2,33.7),(60.6,33.3),(60.6,32.5),(61.0,32.9),(62.6,32.9),(63.0,32.5))
BK((57.5,32.0),(57.6,32.1),(60.2,32.1),(60.6,32.5)); BK((60.4,37.8),(60.5,37.7),(61.0,37.7),(61.4,37.3)); BK((64.5,37.6),(64.5,36.9),(63.4,36.9),(63.0,36.5))
if {k for k in used if used[k]==VC}!={(56.6,35.7),(59.8,36.5),(61.4,37.3),(63.0,36.5),(60.6,34.9),(61.4,34.1),(61.4,35.7),(60.6,33.3),(60.6,32.5),(63.0,32.5)}: print('CORE HOLES MOVED',sorted(k for k in used if used[k]==VC))
tr('VBAT',[pad('U1','C1'),(54.9,38.5),(54.2,39.2),pad('C6',1)],.2)
# --- PC USB pair, 0.12 mm wide, 0.13 mm apart, for 90 ohm on JLC04161H-3313: up out of the chip's top edge, right, and down to the surge protection
DP,DM='USB_DP','USB_DM'; a9,b9=pad('U1','A9'),pad('U1','B9'); p1,p3=pad('U5',1),pad('U5',3)
tr(DM,[b9,(62.2,39.7),(62.2,40.5)],TW); tr(DP,[a9,(61.8,40.5)],TW)
tr(DM,[(62.2,40.5),(62.2,40.955),(62.27,41.025),(76.6,41.025),(76.725,40.9),(76.725,p3[1]+.33),(77.05,p3[1]),p3],.12)
tr(DP,[(61.8,40.5),(61.8,41.0),(62.075,41.275),(76.72,41.275),(76.975,41.02),(76.975,p1[1]+.23),(77.2,p1[1]),p1],.12)
OFF[:]=[21.2+5.0,8.0]   # the socket's own tracks are in version 5 positions
tr(DM,[pad('U5',3),pad('U5',4),(54.55,24.88),(54.7,25.03),(54.7,26.27),(54.85,26.42),(55.95,26.42)],.2); tr(DM,[(54.7,25.42),(55.95,25.42)],.2)
tr(DP,[pad('U5',1),pad('U5',6),(55.0,26.78),(55.14,26.92),(56.9,26.92),(57.1,26.72),(57.1,26.12),(56.9,25.92),(55.95,25.92)],.2)
VU,VB='VBUS_USB','VBUS'
tr(VU,[(55.95,23.72),(55.0,23.72),(54.49,23.2),pad('F1',1)],.5); tr(VU,[pad('U5',5),(52.55,25.5)],.3); tr(VU,[(52.55,25.5),(53.15,25.5)],.4,B); via(VU,52.55,25.5); tr(VU,[(55.95,28.62),(54.4,28.62)],.4); via(VU,54.4,28.62)
tr(VU,[(54.4,28.62),(53.15,27.37),(53.15,23.34),(54.49,22.0)],.5,B); via(VU,54.49,22.0)
for q in((55.95,22.92),(55.95,29.42)): tr(G,[q,(56.87,21.85 if q[1]<25 else 30.49)],.4)
OFF[:]=[0,0]
# --- 3.3 V switching regulator: short, wide input and switch paths
vi,sw,en,fb,gn=(pad('U2',n) for n in(4,3,1,5,2)); f2,ci=pad('F1',2),pad('C42',1)
tr(VB,[f2,(f2[0],25.6),ci],.6); tr(VB,[ci,vi],.5); tr(VB,[vi,(82.65,vi[1]),(83.0,vi[1]-.35),(83.0,en[1]+.35),(83.35,en[1]),en],.2)
tr('SW33',[sw,pad('L1',1)],.6); via(G,84.95,gn[1]-.05); tr(G,[gn,(84.95,gn[1]-.05)],.4)
o=pad('L1',2); tr(V3,[o,(o[0],21.2),pad('C14',1),pad('C15',1)],.8)
for y in(21.3,20.6,19.9,19.2): via(V3,89.0,y); tr(V3,[(89.0,y),(pad('C14',1)[0],max(min(y,20.6),19.1))],.4)
tr('FB33',[fb,pad('R62',1)],.2); tr('FB33',[fb,(fb[0],20.75),pad('R61',2)],.2)
# --- secure chip, W72 and flash centre pads
tr(V3,[pad('U6',12),pad('C45',1)],.25)
ex,ey=pad('U6',21); [via(G,ex+i,ey+j) for i in(-.6,.6) for j in(-.6,.6)]
ex,ey=pad('U7',9); [via(G,ex+i,ey+j) for i in(-1.5,-.5,.5,1.5) for j in(-1,0,1)]
ex,ey=pad('U10',49)
for i in(-1.35,0,1.35):   # hole pattern under the W72 from version 5c, between its paste openings
    for j in(-1.665,-.555,.555,1.665): via(G,ex+i,ey+j)
u5=pad('U5',2); via(G,78.62,34.1); tr(G,[u5,(78.62,34.1)],.3)
# --- every other 3.3 V and ground pad drops straight to its plane
def segd(px,py,a,c):
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy; t=max(0,min(1,((px-a[0])*dx+(py-a[1])*dy)/L)) if L else 0; return math.hypot(px-a[0]-t*dx,py-a[1]-t*dy)
rd=lambda x,y,p:max(0,math.hypot(x-p[9][0],y-p[9][1])-p[10]) if p[10] else math.hypot(max(p[1]-x,0,x-p[3]),max(p[2]-y,0,y-p[4]))
holes=list(HOLES)
WV='/W72_3V3'; ix0,iy0,ix1,iy1=ISLAND
def viaok(n,x,y,own=.32):
    if n==WV and not(ix0+.5<x<ix1-.5 and iy0+.5<y<iy1-.5): return False
    if n==V3 and (ix0-.5<x<ix1+.5 and iy0-.5<y<iy1+.5 or ISL18[0]-.5<x<ISL18[2]+.5 and ISL18[1]-.5<y<ISL18[3]+.5): return False
    if n==W18 and not(ISL18[0]+.4<x<ISL18[2]-.4 and ISL18[1]+.4<y<ISL18[3]-.4): return False
    if not(.7<x<W-.7 and .7<y<H-.7) or any(math.dist((x,y),h)<3.6 for h in holes) or (x>W-2 and 26.5<y<42) or (x<2 and 12.5<y<27.5): return False
    for p in pads:
        d=rd(x,y,p)
        if d<(own if p[0]==n else VD/2+((.21 if p[0][0]=='*' else CL+.06) if p[6] else CL+.02)): return False
    for t in tracks:
        if t[0]!=n and segd(x,y,t[2],t[3])<VD/2+CL+t[4]/2+.01: return False
    return all(math.dist((x,y),v[1:])>=(.62 if v[0]==n else VD+CL+.02) for v in vias)
def trok(n,a,c,w):
    for i in range(41):
        x,y=a[0]+(c[0]-a[0])*i/40,a[1]+(c[1]-a[1])*i/40
        if any(p[0]!=n and rd(x,y,p)<w/2+CL for p in pads) or any(t[0]!=n and t[1]==F and segd(x,y,t[2],t[3])<w/2+CL+t[4]/2 for t in tracks) or any(v[0]!=n and math.dist((x,y),v[1:])<w/2+CL+VD/2 for v in vias): return False
    return True
# leave a lane outside the main chip's legs
def reserved(x,y): m=max(abs(x-P['U1'][5]),abs(y-P['U1'][6])); return 5.7<m<7.6
for p in sorted(pads,key=lambda p:(p[7]!='U3',p[7])):
    n,c=p[0],p[9]
    if n not in(V3,G,WV,W18) or p[6] or p[7] in('U1','J1') or (p[7],p[8]) in(('U6','21'),('U7','9'),('U10','49')) or (p[7],p[8]) in(('BT1','2'),('U6','12'),('C14','1'),('C15','1'),('U2','2'),('C53','1')): continue
    if any(v[0]==n and math.dist(v[1:],c)<.9 and trok(n,c,v[1:],.25) for v in vias):
        v=min((v for v in vias if v[0]==n),key=lambda v:math.dist(v[1:],c)); tr(n.lstrip('/'),[c,v[1:]]); continue
    q=lambda z:math.dist(z,c)+(1.0 if reserved(*z) else 0)
    allp,allt,allv=pads,tracks,vias; near=lambda t:segd(c[0],c[1],t[2],t[3])<4.5
    pads,tracks,vias=[z for z in pads if rd(*c,z)<4.5],[t for t in tracks if near(t)],[v for v in vias if math.dist(v[1:],c)<4.5]
    best=next(((0,*z) for z in sorted(((round(c[0],1)+i*.1,round(c[1],1)+j*.1) for i in range(-30,31) for j in range(-30,31)),key=q) if q(z)<3.2 and viaok(n,*z) and trok(n,c,z,.25)),None)
    pads,tracks,vias=allp,allt,allv
    if best: via(n.lstrip('/'),best[1],best[2]); tr(n.lstrip('/'),[c,best[1:]])
    else: print('NO VIA',p[7],p[8],n)
via('SE_SCL',66.2,29.3); tr('SE_SCL',[pad('U1','P15'),(66.2,29.3)],TW)   # the memory wires close this ball in, so it goes down here
import json
if os.path.exists('tools/mem6b-routes.json') and not os.environ.get("GEOM"):   # the fast memory and the flash, wired and length-matched beforehand by mem6b.py
    for n,a,z,segs,vs in json.load(open('tools/mem6b-routes.json')):
        for v in vs:
            if not any(q[0]==n and math.dist(q[1:],v)<1e-3 for q in vias): via(n[1:],*v)
        for l,p0,p1 in segs: tr(n[1:],[p0,p1],.14,(F,B)[l])
if os.environ.get("GEOM"):
    import json; json.dump(dict(pads=[[p[0],*p[1:5],int(p[6]),p[7],p[8],list(p[9]),p[10]] for p in pads],tracks=[[t[0],0 if t[1]==F else 1,t[2],t[3],t[4]] for t in tracks],vias=vias),open("out/geom.json","w")); raise SystemExit
# --- signals: rip-up router
g=.1; nx,ny=int(W/g)+1,int(H/g)+1; gx,gy=np.meshgrid(np.arange(nx)*g,np.arange(ny)*g)
def win(x0,y0,x1,y1,m=.8):   # only the grid cells near an item matter
    return (slice(max(0,int((y0-m)/g)),max(0,int((y1+m)/g)+2)),slice(max(0,int((x0-m)/g)),max(0,int((x1+m)/g)+2)))
def rects(p):
    w=win(*p[1:5]); X,Y=gx[w],gy[w]
    if p[10]: return w,np.maximum(0,np.hypot(X-p[9][0],Y-p[9][1])-p[10])
    return w,np.hypot(np.maximum(np.maximum(p[1]-X,0),X-p[3]),np.maximum(np.maximum(p[2]-Y,0),Y-p[4]))
def sd(a,c,r):
    w=win(min(a[0],c[0])-r,min(a[1],c[1])-r,max(a[0],c[0])+r,max(a[1],c[1])+r); X,Y=gx[w],gy[w]
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy or 1; t=np.clip(((X-a[0])*dx+(Y-a[1])*dy)/L,0,1); return w,np.hypot(X-a[0]-t*dx,Y-a[1]-t*dy)-r
edge=(gx<.4)|(gy<.4)|(gx>W-.4)|(gy>H-.4)|((gx>W-2.2)&(gy>26.2)&(gy<42.2))|((gx<2.2)&(gy>12.2)&(gy<27.8)); 
for h in holes: edge|=np.hypot(gx-h[0],gy-h[1])<3.4
PD=[(p,*rects(p)) for p in pads]; TD=[(t,*sd(t[2],t[3],t[4]/2)) for t in tracks]; VDs=[(v,*sd(v[1:],v[1:],VD/2)) for v in vias]; e=1e-6
def masks(n):
    f=edge.copy(); k=edge.copy(); v=edge.copy()|(gx<.7)|(gy<.7)|(gx>W-.7)|(gy>H-.7)
    for p,w,d in PD:
        if p[0]!=n:
            m=d<TW/2+CL+.012-e; f[w]|=m; v[w]|=d<VD/2+CL+(.06 if p[6] else .012)-e
            if p[6]: k[w]|=m
        else: v[w]|=d<VD/2+.05
    for t,w,d in TD:
        if t[0][:3]=='/M_' and t[2][1]<27.5: d=d-.1   # other wires keep twice as far from the memory's
        if t[0]!=n: (f if t[1]==F else k)[w]|=d<TW/2+CL-e; v[w]|=d<VD/2+CL-e
    for q,w,d in VDs:
        m=d<TW/2+CL-e
        if q[0]!=n: f[w]|=m; k[w]|=m
        v[w]|=d<VD/2+(CL if q[0]!=n else .1)-e
    for q in vias:
        if q[0]==n: v[cell(q[1:])]=False   # changing sides at a hole of its own is fine
    return f,k,v
nets={}
for p in pads:
    if p[0][0]!='/' and p[0] not in(): continue
    if p[0][:3] in('/M_','/F_') or p[0] in('/VCORE','/SW33','/FB33','/SW12','/1V8','/USB_DP','/USB_DM','/VBUS','/VBUS_USB'): continue
    if p[0]==WV and (p[7],p[8]) not in(('J8','1'),('Q1','3'),('R109','1')): continue   # the rest reach the island by vias
    nets.setdefault(p[0],[]).append(p)
links=[]
for n,ps in nets.items():
    done=[ps[0]]; rest=ps[1:]
    while rest:
        q,a=min(((q,a) for q in rest for a in done),key=lambda z:math.dist(z[0][9],z[1][9])); links.append((n,q,a)); done.append(q); rest.remove(q)
links.sort(key=lambda l:(l[0]!='/M_CLK',l[0][:5]!='/OSC_',l[0][:3]!='/M_',l[0][:3]!='/F_'))   # the memory's clock first, then the rest of its wires
cell=lambda c:(int(round(c[1]/g)),int(round(c[0]/g)))
ids={n:i for i,n in enumerate(nets)}; data=[f'{nx} {ny} {len(links)} {g} 12\n'.encode()]; memo={}
for n,q,a in links:
    memo.setdefault(n,None); memo[n]=memo[n] or masks(n); f,k,v=memo[n]; f=f.copy(); iy,ix=cell(q[9]); go=np.zeros_like(f); ay,ax=cell(a[9]); go[ay,ax]=1; f[iy,ix]=f[ay,ax]=0; o=go if a[6] else np.zeros_like(go)
    data.append(f'{ids[n]} {iy*nx+ix}\n'.encode()+b''.join(m.astype(np.uint8).tobytes() for m in(f,k,v,go,o)))
data=b''.join(data); print('links',len(links),flush=True)
cF=np.full((ny,nx),10,np.uint8); cB=cF.copy(); box=lambda a,b_,c_,d_:(gx>a)&(gx<b_)&(gy>c_)&(gy<d_)
cF[box(44,54,28,34)]=40; cB[box(44,54,28,34)]=40; cF[box(81,89.5,18.5,26)]=60; cB[box(81,89.5,21,26)]=30; cB[box(cz[0],cz[2],cz[1],cz[3])]=60; cB[box(*[strip[i] for i in(0,2,1,3)])]=250   # stay off the crystal, the regulators and the core supply
PR=[]
if os.environ.get('DUMP'):
    open('out/data.bin','wb').write(data); import json; json.dump(list(nets),open('out/nets.json','w')); np.save('out/cF.npy',cF); np.save('out/cB.npy',cB); print('dumped',nx,ny,cz,strip); raise SystemExit
def run(seed):
    j=np.kron(np.random.default_rng(seed).integers(0,1+2*(seed>=1000),(2,ny//30+1,nx//30+1),dtype=np.uint8),np.ones((1,30,30),np.uint8))[:,:ny,:nx]; p_=subprocess.Popen(['./pathfind',str(TW),str(CL),str(VD),'999','60','12','0','150',str(seed)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE); PR.append(p_)
    o_,e_=p_.communicate(data+(cF+j[0]).tobytes()+(cB+j[1]).tobytes()); open(f'out/route{seed}.log','wb').write(e_); return int(e_.decode().split()[-1]),seed,0,o_
from concurrent.futures import ThreadPoolExecutor,as_completed
ex=ThreadPoolExecutor(4); rs=[]
for q in as_completed([ex.submit(run,s_) for s_ in SEEDS]):   # the first clean layout wins, so stop the others
    rs.append(q.result())
    if rs[-1][0]==0: [p_.kill() for p_ in PR]; break
print('router conflicts by seed',[(q[1],q[0]) for q in rs]); rs=min(rs)[3]
N=nx*ny; seen=set()
for (n,q,a),line in zip(links,rs.decode().split('\n')):
    p=[int(z) for z in line.split()[1:]]
    if not p: print('UNROUTED',n,q[7],a[7]); continue
    pt=lambda z:(round((z%N)%nx*g,3),round((z%N)//nx*g,3)); s=[pt(z) for z in p]; l=[z//N for z in p]
    tr(n[1:],[q[9],s[0]],TW); tr(n[1:],[s[-1],a[9]],TW); i=0
    while i<len(p)-1:
        if l[i]!=l[i+1]:
            near=[v[1:] for v in vias if v[0]==n and 1e-6<math.dist(v[1:],s[i])<.56]
            if near: tr(n[1:],[s[i],near[0]],TW,F); tr(n[1:],[s[i],near[0]],TW,B)   # use the via that is already there
            elif (n,s[i]) not in seen and not any(v[0]==n and math.dist(v[1:],s[i])<1e-3 for v in vias): seen.add((n,s[i])); via(n[1:],*s[i])
            i+=1; continue
        j=i+1; d=(round(s[j][0]-s[i][0],3),round(s[j][1]-s[i][1],3))
        while j<len(p)-1 and l[j+1]==l[i] and (round(s[j+1][0]-s[j][0],3),round(s[j+1][1]-s[j][1],3))==d: j+=1
        tr(n[1:],[s[i],s[j]],TW,(F,B)[l[i]]); i=j
# --- planes
def zone(l,n,pr,box=(.4,.4,W-.4,H-.4),cl=.2,solid=False):
    z=pcbnew.ZONE(b); z.SetLayer(l); z.SetNet(b.FindNet(n)); z.SetLocalClearance(mm(cl)); z.SetMinThickness(mm(.1 if cl<.2 else .2)); z.SetThermalReliefGap(mm(.2)); z.SetThermalReliefSpokeWidth(mm(.3)); z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    o=z.Outline(); o.NewOutline(); [o.Append(XY(x,y)) for x,y in(((box[0],box[1]),(box[2],box[1]),(box[2],box[3]),(box[0],box[3])) if len(box)==4 else ((cz[0],cz[1]),(cz[2],cz[1]),(cz[2],cz[3]),(cz[0],cz[3]),(cz[0],strip[3]),(strip[0],strip[3]),(strip[0],strip[1]),(cz[0],strip[1])))]; z.SetAssignedPriority(pr)
    if solid: z.SetPadConnection(pcbnew.ZONE_CONNECTION_FULL)
    b.Add(z)
for l,n in((F,G),(pcbnew.In1_Cu,G),(pcbnew.In2_Cu,V3),(B,G)): zone(l,n,0,cl=.11 if l in(pcbnew.In1_Cu,pcbnew.In2_Cu) else .2)
zone(pcbnew.In2_Cu,W18,1,ISL18,.11); zone(B,VC,2,(cz,strip),.11,True)
zone(pcbnew.In2_Cu,WV,1,ISLAND)
def stitch():
    k=0
    for y in np.arange(1.2,H-1,.4):
        for x in np.arange(1.2,W-1,.4):
            x,y=round(float(x),2),round(float(y),2)
            if all(math.dist((x,y),v[1:])>4 for v in vias if v[0]==G) and viaok(G,x,y): via(G,x,y); k+=1
    print('stitching vias',k)
def near():   # a ground hole beside every hole of the memory, for its return current
    k=0
    for q in [v for v in vias if v[0][:3]=='/M_']:
        if any(v[0]==G and math.dist(v[1:],q[1:])<.9 for v in vias): continue
        z=next((z for z in sorted(((round(q[1]+i*.1,2),round(q[2]+j*.1,2)) for i in range(-9,10) for j in range(-9,10)),key=lambda z:math.dist(z,q[1:])) if .6<math.dist(z,q[1:])<1.25 and viaok(G,*z)),None)
        if z: via(G,*z); k+=1
    print('ground holes added by the memory',k)
near(); stitch()
# --- labels
def st(t,x,y,s=.8,rot=0,l=pcbnew.F_SilkS):
    q=pcbnew.PCB_TEXT(b); q.SetText(t); q.SetPosition(XY(x,y)); q.SetLayer(l); q.SetTextSize(pcbnew.VECTOR2I(mm(s),mm(s))); q.SetTextThickness(mm(max(.1,s*.15))); q.SetTextAngleDegrees(rot); q.SetMirrored(l==pcbnew.B_SilkS); b.Add(q)
exec(open('tools/silk6b.py').read())
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save('v6/HSM6B.kicad_pcb'); print('tracks',len(tracks),'vias',len(vias))
for n in sorted({t[0] for t in tracks if t[0][:3] in('/M_','/F_') or t[0][:5]=='/USB_'}): print(n,round(sum(math.dist(t[2],t[3]) for t in tracks if t[0]==n),1),'mm,',sum(v[0]==n for v in vias),'vias')
