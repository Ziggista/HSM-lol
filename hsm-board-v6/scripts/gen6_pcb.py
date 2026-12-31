"""Family 6 board, step 2: tracks, planes, vias and labels. Runs in the KiCad 9 container after gen6_place.py. Positions in mm from the lower left corner, y up."""
import sys,math,subprocess; sys.path.insert(0,'tools')
import pcbnew,numpy as np
import design5c
from design6 import P,V as V3,G,W,H,HOLES,ISLAND
F,B=pcbnew.F_Cu,pcbnew.B_Cu; mm=pcbnew.FromMM; T=pcbnew.ToMM; X0,Y0=40.0,110.0; OFF=[0,0]
XY=lambda x,y:pcbnew.VECTOR2I(mm(round(X0+x,4)),mm(round(Y0-y,4)))
b=pcbnew.LoadBoard('v6/HSM6.kicad_pcb'); at=lambda p:(T(p.x)-X0,Y0-T(p.y))
tracks=[];vias=[];TW,CL,VD=.15,.15,.5
def nn(n): return n if n in(V3,G) else '/'+n
def tr(n,pts,w=.25,l=F):
    pts=[(p[0]+OFF[0],p[1]+OFF[1]) for p in pts]
    for a,c in zip(pts,pts[1:]):
        if math.dist(a,c)<1e-6: continue
        t=pcbnew.PCB_TRACK(b); t.SetStart(XY(*a)); t.SetEnd(XY(*c)); t.SetWidth(mm(w)); t.SetLayer(l); t.SetNet(b.FindNet(nn(n))); b.Add(t); tracks.append((nn(n),l,a,c,w))
def via(n,x,y,dr=.3):
    x+=OFF[0]; y+=OFF[1]
    v=pcbnew.PCB_VIA(b); v.SetPosition(XY(x,y)); v.SetWidth(mm(VD)); v.SetDrill(mm(dr)); v.SetNet(b.FindNet(nn(n))); b.Add(v); vias.append((nn(n),x,y))
pads=[]  # net, x0,y0,x1,y1, front?, through?, ref, number, centre
for f in b.GetFootprints():
    for p in f.Pads():
        bb=p.GetEffectivePolygon(F).BBox() if p.IsOnLayer(F) else p.GetBoundingBox(); x0,y0=at(bb.GetOrigin()); x1,y1=at(bb.GetEnd()); th=p.GetDrillSize().x>0
        if not th and not p.IsOnLayer(F): continue
        net=p.GetNetname() if p.GetNetCode() else f'*{len(pads)}'
        pads.append((net,min(x0,x1),min(y0,y1),max(x0,x1),max(y0,y1),True,th,f.GetReference(),p.GetNumber(),at(p.GetPosition())))
def pad(r,n): q=[p[9] for p in pads if p[7]==r and p[8]==str(n)][0]; return (q[0]-OFF[0],q[1]-OFF[1])
u=lambda n:pad('U1',n)
A=(P['U1'][5],P['U1'][6])
def cap(ref): return pad(ref,1)
# --- main chip. Ground pins go inwards to a hole under the chip, supply pins outwards to their capacitor and inwards to a second hole
def inn(n,k,t=0):   # k mm inwards from the pad centre, t mm along the row
    x,y=u(n); s=(n-1)//25; return ((x+k,y+t),(x+t,y+k),(x-k,y+t),(x+t,y-k))[s]
def gnd(n,k=1.38,t=0): p=inn(n,k,t); via(G,*p); tr(G,[u(n),inn(n,.95),p],.2)
def sup(n,k=2.0,t=0): p=inn(n,k,t); via(V3,*p); tr(V3,[u(n),inn(n,1.0),p],.2)
for n,t in((8,.05),(12,-.2),(20,0),(31,0),(35,0),(41,0),(47,0),(57,.05),(68,.05),(79,0),(95,-.05)): gnd(n,1.38,t)
tr(G,[u(13),inn(13,.95),inn(12,1.38,-.2)],.2)
for n,t in((9,-.05),(15,0),(23,0),(30,-.05),(36,.05),(42,.05),(48,.05),(58,.2),(69,.2),(85,0),(96,-.2)): sup(n,2.0,t)
sup(78,1.7,.3); tr(V3,[u(77),inn(77,1.0),inn(78,1.7,.3)],.2); tr(V3,[u(14),inn(14,.95),inn(15,1.0),u(15)],.2)
def out(n,ref,net,w=.25):
    a,z=u(n),cap(ref); e=inn(n,-1.0); tr(net,[a,e,z],w)
for n,ref in((9,'C8'),(14,'C5'),(15,'C7'),(23,'C2'),(30,'C16'),(36,'C17'),(42,'C18'),(48,'C19'),(58,'C3'),(69,'C4'),(78,'C33'),(85,'C36'),(96,'C38')): out(n,ref,V3)
tr(V3,[cap('C16'),cap('C32')],.3); tr(V3,[cap('C33'),cap('C34')],.3); tr(V3,[u(77),inn(77,-1.0),cap('C34')],.25)
out(56,'C11','VCORE',.3); out(67,'C12','VCORE',.3); out(82,'C35','VCORE'); out(94,'C37','VCORE',.3); tr('VBAT',[u(1),(cap('C6')[0],40.65),cap('C6')],.25)
bx,by=66.0,39.4   # the core supply's own track, a loop under the chip that joins VCAP2, 3, 4 and DVDD
tr('VCORE',[(u(56)[0]-.5,u(56)[1]),(bx,u(56)[1]),(bx,by),(u(94)[0],by),(u(94)[0],u(94)[1]-.5)],.3); tr('VCORE',[(u(67)[0]-.5,u(67)[1]),(bx,u(67)[1])],.3); tr('VCORE',[(u(82)[0],by),(u(82)[0],u(82)[1]-.5)],.25)
for n in(56,67,82,94): tr('VCORE',[u(n),inn(n,.5)],.25)
# --- 24 MHz crystal
yi,yo=u(5)[1],u(6)[1]; tr('OSC_IN',[u(5),(50.9,yi),(50.25,pad('Y1',3)[1]),pad('Y1',3),pad('C9',1)],.15); tr('OSC_OUT',[u(6),(50.9,yo),(50.6,38.3),(47.5,38.3),pad('Y1',1)],.15); tr('OSC_OUT',[pad('Y1',1),pad('C10',1)],.2)
# --- PC USB pair, 0.25 mm wide, 0.15 mm apart: off the chip's top edge, right, and down to the surge protection
DP,DM='USB_DP','USB_DM'; p1,p3=pad('U5',1),pad('U5',3); q=.4
tr(DM,[u(80),(u(80)[0],45.0),(u(80)[0]+.3,45.3),(71.7,45.3),(72.0,45.0),(72.0,39.2),(72.75,38.45),(72.75,p1[1]+.23),(73.38,p1[1]-q),(p3[0]-.8-(p1[1]-q-p3[1]),p1[1]-q),(p3[0]-.8,p3[1]),p3])
tr(DP,[u(81),(u(81)[0],45.17),(u(81)[0]+.53,45.7),(71.87,45.7),(72.4,45.17),(72.4,39.37),(73.15,38.62),(73.15,p1[1]+.4),(73.55,p1[1]),p1])
OFF[:]=[21.2+5.0,8.0]   # the socket's own tracks are in version 5 positions
tr(DM,[pad('U5',3),pad('U5',4),(54.55,24.88),(54.7,25.03),(54.7,26.27),(54.85,26.42),(55.95,26.42)],.2); tr(DM,[(54.7,25.42),(55.95,25.42)],.2)
tr(DP,[pad('U5',1),pad('U5',6),(55.0,26.78),(55.14,26.92),(56.9,26.92),(57.1,26.72),(57.1,26.12),(56.9,25.92),(55.95,25.92)],.2)
tr('CC1',[(55.95,24.92),(55.15,24.92),(54.33,24.1),(51.5,24.1),(50.81,23.4),pad('R53',1)],.155); tr('CC2',[(55.95,27.92),(51.6,27.92),pad('R52',1)],.155)
VU,VB='VBUS_USB','VBUS'
tr(VU,[(55.95,23.72),(55.0,23.72),(54.49,23.2),pad('F1',1)],.5); tr(VU,[pad('U5',5),(52.54,25.83)],.3); via(VU,52.54,25.83); tr(VU,[(55.95,28.62),(54.4,28.62)],.4); via(VU,54.4,28.62)
tr(VU,[(54.4,28.62),(52.54,26.76),(52.54,23.95),(54.49,22.0)],.5,B); via(VU,54.49,22.0)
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
    for j in(-1.665,-.555,.555,1.665): via(G,ex+i,ey+j,.25)
# --- every other 3.3 V and ground pad drops straight to its plane
def segd(px,py,a,c):
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy; t=max(0,min(1,((px-a[0])*dx+(py-a[1])*dy)/L)) if L else 0; return math.hypot(px-a[0]-t*dx,py-a[1]-t*dy)
rd=lambda x,y,p:math.hypot(max(p[1]-x,0,x-p[3]),max(p[2]-y,0,y-p[4]))
holes=list(HOLES)
WV='/W72_3V3'; ix0,iy0,ix1,iy1=ISLAND
def viaok(n,x,y,own=.32):
    if n==WV and not(ix0+.5<x<ix1-.5 and iy0+.5<y<iy1-.5): return False
    if n==V3 and ix0-.5<x<ix1+.5 and iy0-.5<y<iy1+.5: return False
    if not(.7<x<W-.7 and .7<y<H-.7) or any(math.dist((x,y),h)<3.6 for h in holes) or (x>W-2 and 26.5<y<42) or (x<2 and 12.5<y<27.5): return False
    for p in pads:
        d=rd(x,y,p)
        if d<(own if p[0]==n else VD/2+CL+.02): return False
    for t in tracks:
        if t[0]!=n and segd(x,y,t[2],t[3])<VD/2+CL+t[4]/2+.01: return False
    return all(math.dist((x,y),v[1:])>=(.62 if v[0]==n else VD+CL+.02) for v in vias)
def trok(n,a,c,w):
    for i in range(41):
        x,y=a[0]+(c[0]-a[0])*i/40,a[1]+(c[1]-a[1])*i/40
        if any(p[0]!=n and rd(x,y,p)<w/2+CL for p in pads) or any(t[0]!=n and t[1]==F and segd(x,y,t[2],t[3])<w/2+CL+t[4]/2 for t in tracks) or any(v[0]!=n and math.dist((x,y),v[1:])<w/2+CL+VD/2 for v in vias): return False
    return True
# leave a lane outside the main chip's legs
def reserved(x,y): m=max(abs(x-P['U1'][5]),abs(y-P['U1'][6])); return 8.0<m<10.6
for p in sorted(pads,key=lambda p:(p[7]!='U3',p[7])):
    n,c=p[0],p[9]
    if n not in(V3,G,WV) or p[6] or p[7] in('U1','J1') or (p[7],p[8]) in(('U6','21'),('U7','9'),('U10','49')) or (p[7],p[8]) in(('BT1','2'),('U6','12'),('C14','1'),('C15','1'),('U2','2')): continue
    if any(v[0]==n and math.dist(v[1:],c)<.9 and trok(n,c,v[1:],.25) for v in vias):
        v=min((v for v in vias if v[0]==n),key=lambda v:math.dist(v[1:],c)); tr(n.lstrip('/'),[c,v[1:]]); continue
    q=lambda z:math.dist(z,c)+(1.0 if reserved(*z) else 0)
    allp,allt,allv=pads,tracks,vias; near=lambda t:segd(c[0],c[1],t[2],t[3])<4.5
    pads,tracks,vias=[z for z in pads if rd(*c,z)<4.5],[t for t in tracks if near(t)],[v for v in vias if math.dist(v[1:],c)<4.5]
    best=next(((0,*z) for z in sorted(((round(c[0],1)+i*.1,round(c[1],1)+j*.1) for i in range(-30,31) for j in range(-30,31)),key=q) if q(z)<3.2 and viaok(n,*z) and trok(n,c,z,.25)),None)
    pads,tracks,vias=allp,allt,allv
    if best: via(n.lstrip('/'),best[1],best[2]); tr(n.lstrip('/'),[c,best[1:]])
    else: print('NO VIA',p[7],p[8],n)
# --- signals: rip-up router
g=.1; nx,ny=int(W/g)+1,int(H/g)+1; gx,gy=np.meshgrid(np.arange(nx)*g,np.arange(ny)*g)
def win(x0,y0,x1,y1,m=.8):   # only the grid cells near an item matter
    return (slice(max(0,int((y0-m)/g)),max(0,int((y1+m)/g)+2)),slice(max(0,int((x0-m)/g)),max(0,int((x1+m)/g)+2)))
def rects(p):
    w=win(*p[1:5]); X,Y=gx[w],gy[w]; return w,np.hypot(np.maximum(np.maximum(p[1]-X,0),X-p[3]),np.maximum(np.maximum(p[2]-Y,0),Y-p[4]))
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
            m=d<TW/2+CL-e; f[w]|=m; v[w]|=d<VD/2+CL-e
            if p[6]: k[w]|=m
        else: v[w]|=d<VD/2+.05
    for t,w,d in TD:
        if t[0]!=n: (f if t[1]==F else k)[w]|=d<TW/2+CL-e; v[w]|=d<VD/2+CL-e
    for q,w,d in VDs:
        m=d<TW/2+CL-e
        if q[0]!=n: f[w]|=m; k[w]|=m
        v[w]|=d<VD/2+(CL if q[0]!=n else .1)-e
    return f,k,v
nets={}
for p in pads:
    if p[0][0]!='/' and p[0] not in(): continue
    if p[0] in('/VCORE','/SW33','/FB33','/OSC_IN','/OSC_OUT','/USB_DP','/USB_DM','/CC1','/CC2','/VBUS','/VBUS_USB'): continue
    if p[0]==WV and (p[7],p[8]) not in(('J8','1'),('Q1','3'),('R109','1')): continue   # the rest reach the island by vias
    nets.setdefault(p[0],[]).append(p)
links=[]
for n,ps in nets.items():
    done=[ps[0]]; rest=ps[1:]
    while rest:
        q,a=min(((q,a) for q in rest for a in done),key=lambda z:math.dist(z[0][9],z[1][9])); links.append((n,q,a)); done.append(q); rest.remove(q)
links.sort(key=lambda l:(l[0]!='/M_CLK',l[0][:3]!='/M_'))   # the memory's clock first, then the rest of its wires
cell=lambda c:(int(round(c[1]/g)),int(round(c[0]/g)))
ids={n:i for i,n in enumerate(nets)}; data=[f'{nx} {ny} {len(links)} {g} 12\n'.encode()]; memo={}
for n,q,a in links:
    memo.setdefault(n,None); memo[n]=memo[n] or masks(n); f,k,v=memo[n]; f=f.copy(); iy,ix=cell(q[9]); go=np.zeros_like(f); ay,ax=cell(a[9]); go[ay,ax]=1; f[iy,ix]=f[ay,ax]=0; o=go if a[6] else np.zeros_like(go)
    data.append(f'{ids[n]} {iy*nx+ix}\n'.encode()+b''.join(m.astype(np.uint8).tobytes() for m in(f,k,v,go,o)))
data=b''.join(data); print('links',len(links),flush=True)
cF=np.full((ny,nx),10,np.uint8); cB=cF.copy(); box=lambda a,b_,c_,d_:(gx>a)&(gx<b_)&(gy>c_)&(gy<d_)
cF[box(46,52.4,36.8,42)]=60; cB[box(46,52.4,36.8,42)]=40; cF[box(81,89.5,18.5,26)]=60; cB[box(81,89.5,21,26)]=30   # stay off the crystal and the regulator
PR=[]
def run(seed):
    j=np.kron(np.random.default_rng(seed).integers(0,1+2*seed,(2,ny//30+1,nx//30+1),dtype=np.uint8),np.ones((1,30,30),np.uint8))[:,:ny,:nx]; p_=subprocess.Popen(['./pathfind',str(TW),str(CL),str(VD),'60'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE); PR.append(p_)
    o_,e_=p_.communicate(data+(cF+j[0]).tobytes()+(cB+j[1]).tobytes()); open(f'out/route{seed}.log','wb').write(e_); return int(e_.decode().split()[-1]),seed,0,o_
from concurrent.futures import ThreadPoolExecutor,as_completed
ex=ThreadPoolExecutor(4); rs=[]
for q in as_completed([ex.submit(run,s_) for s_ in range(4)]):   # the first clean layout wins, so stop the others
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
            elif (n,s[i]) not in seen: seen.add((n,s[i])); via(n[1:],*s[i])
            i+=1; continue
        j=i+1; d=(round(s[j][0]-s[i][0],3),round(s[j][1]-s[i][1],3))
        while j<len(p)-1 and l[j+1]==l[i] and (round(s[j+1][0]-s[j][0],3),round(s[j+1][1]-s[j][1],3))==d: j+=1
        tr(n[1:],[s[i],s[j]],TW,(F,B)[l[i]]); i=j
# --- planes
def zone(l,n,pr,box=(.4,.4,W-.4,H-.4)):
    z=pcbnew.ZONE(b); z.SetLayer(l); z.SetNet(b.FindNet(n)); z.SetLocalClearance(mm(.2)); z.SetMinThickness(mm(.2)); z.SetThermalReliefGap(mm(.2)); z.SetThermalReliefSpokeWidth(mm(.3)); z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    o=z.Outline(); o.NewOutline(); [o.Append(XY(x,y)) for x,y in((box[0],box[1]),(box[2],box[1]),(box[2],box[3]),(box[0],box[3]))]; z.SetAssignedPriority(pr); b.Add(z)
for l,n in((F,G),(pcbnew.In1_Cu,G),(pcbnew.In2_Cu,V3),(B,G)): zone(l,n,0)
zone(pcbnew.In2_Cu,WV,1,ISLAND)
def stitch():
    k=0
    for y in np.arange(1.2,H-1,.4):
        for x in np.arange(1.2,W-1,.4):
            x,y=round(float(x),2),round(float(y),2)
            if all(math.dist((x,y),v[1:])>4 for v in vias if v[0]==G) and viaok(G,x,y): via(G,x,y); k+=1
    print('stitching vias',k)
stitch()
# --- labels
def st(t,x,y,s=.8,rot=0,l=pcbnew.F_SilkS):
    q=pcbnew.PCB_TEXT(b); q.SetText(t); q.SetPosition(XY(x,y)); q.SetLayer(l); q.SetTextSize(pcbnew.VECTOR2I(mm(s),mm(s))); q.SetTextThickness(mm(max(.1,s*.15))); q.SetTextAngleDegrees(rot); q.SetMirrored(l==pcbnew.B_SilkS); b.Add(q)
exec(open('tools/silk6.py').read())
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save('v6/HSM6.kicad_pcb'); print('tracks',len(tracks),'vias',len(vias))
for n in sorted({t[0] for t in tracks if t[0][:3]=='/M_' or t[0][:5]=='/USB_'}): print(n,round(sum(math.dist(t[2],t[3]) for t in tracks if t[0]==n),1),'mm,',sum(v[0]==n for v in vias),'vias')
