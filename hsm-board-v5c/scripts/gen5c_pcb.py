"""Version 5c board, step 2: tracks, planes, vias and labels. Runs in the KiCad 9 container after gen5b_place.py. Positions in mm from the lower left corner, y up."""
import sys,math,subprocess; sys.path.insert(0,'tools')
import pcbnew,numpy as np
from design5c import P,V as V3,G,W,H,DX,DY,HOLES,ISLAND
F,B=pcbnew.F_Cu,pcbnew.B_Cu; mm=pcbnew.FromMM; T=pcbnew.ToMM; X0,Y0=40.0,110.0; OFF=[DX,DY]  # version 5 routes below are in version 5 positions
XY=lambda x,y:pcbnew.VECTOR2I(mm(round(X0+x,4)),mm(round(Y0-y,4)))
b=pcbnew.LoadBoard('v5c/HSM5c.kicad_pcb'); at=lambda p:(T(p.x)-X0,Y0-T(p.y))
tracks=[];vias=[];TW,CL,VD=.15,.15,.5
def nn(n): return n if n in(V3,G) else '/'+n
def tr(n,pts,w=.25,l=F):
    pts=[(p[0]+OFF[0],p[1]+OFF[1]) for p in pts]
    for a,c in zip(pts,pts[1:]):
        if math.dist(a,c)<1e-6: continue
        t=pcbnew.PCB_TRACK(b); t.SetStart(XY(*a)); t.SetEnd(XY(*c)); t.SetWidth(mm(w)); t.SetLayer(l); t.SetNet(b.FindNet(nn(n))); b.Add(t); tracks.append((nn(n),l,a,c,w))
def via(n,x,y):
    x+=OFF[0]; y+=OFF[1]
    v=pcbnew.PCB_VIA(b); v.SetPosition(XY(x,y)); v.SetWidth(mm(VD)); v.SetDrill(mm(.3)); v.SetNet(b.FindNet(nn(n))); b.Add(v); vias.append((nn(n),x,y))
pads=[]  # net, x0,y0,x1,y1, front?, through?, ref, number, centre
for f in b.GetFootprints():
    for p in f.Pads():
        bb=p.GetEffectivePolygon(F).BBox() if p.IsOnLayer(F) else p.GetBoundingBox(); x0,y0=at(bb.GetOrigin()); x1,y1=at(bb.GetEnd()); th=p.GetDrillSize().x>0
        if not th and not p.IsOnLayer(F): continue
        net=p.GetNetname() if p.GetNetCode() else f'*{len(pads)}'
        pads.append((net,min(x0,x1),min(y0,y1),max(x0,x1),max(y0,y1),True,th,f.GetReference(),p.GetNumber(),at(p.GetPosition())))
def pad(r,n): q=[p[9] for p in pads if p[7]==r and p[8]==str(n)][0]; return (q[0]-OFF[0],q[1]-OFF[1])
u=lambda n:pad('U1',n)
# --- core supply (switcher) loop, kept short
x28,x29,x30,x31=[u(n)[0] for n in(28,29,30,31)]; yb=u(28)[1]
tr('VLX',[u(28),(x28,18.6),(38.3,18.1)],.25); tr('VLX',[(38.3,18.1),(38.27,14.2)],.3); tr(V3,[u(29),pad('C15',1)],.3)
tr(G,[u(30),(x30,18.4),(40.15,18.05),(40.15,16.08)],.25); tr(G,[pad('C15',2),pad('C11',2)],.4); via(G,40.17,15.5); via(G,40.17,16.35)
tr('VDD11',[u(31),(x31,18.5),(40.8,18.0),pad('C11',1)],.25); tr('VDD11',[pad('L1',2),(41.4,14.2),(42.3,15.1),(42.3,17.0),(41.68,17.62),pad('C11',1)],.4)
tr('VDD11',[u(31),(x31,20.4)],.25); tr('VDD11',[(x31,20.4),(x31,21.4),(34.3,27.4),(34.3,29.4)],.4); tr('VDD11',[(34.3,29.4),u(62)],.25); tr('VDD11',[u(62),(34.3,32.0),(34.6,32.6),pad('C12',1)],.25)
tr(V3,[u(29),(x29,20.6),(38.65,20.9)],.3); via(V3,x29,20.6); via(V3,38.65,20.9); tr(V3,[pad('U6',12),pad('C45',1)],.25)
# --- chip supply and ground legs
def leg(n,net,*pts,w=.25): tr(net,[u(n),*pts],w)
leg(19,V3,(u(19)[0],18.4),pad('C2',1)); leg(33,V3,(43.7,u(33)[1]),pad('C3',1)); leg(48,V3,(43.6,u(48)[1]),pad('C5',1)); leg(64,V3,(u(64)[0],31.9),pad('C4',1))
leg(13,V3,pad('C8',1)); tr(V3,[pad('C8',1),(29.88,21.9),(27.68,21.9),pad('C7',1)])
for n,x,y in((32,41.15,20.6),(47,41.5,28.3),(63,33.55,29.2),(18,33.6,20.7),(12,32.6,23.3)):
    a=u(n); mid=(a[0],y+(.3 if y<25 else -.0)) if n in(32,30,63,18) else (x,a[1]); via(G,x,y); tr(G,[a,(a[0],y),(x,y)] if n in(32,30,63,18) else [a,(x,y)])
# --- crystal
yi,yo=u(5)[1],u(6)[1]; tr('OSC_IN',[u(5),(30.0,yi),(29.35,27.45),pad('Y1',3)],.15); tr('OSC_OUT',[u(6),(29.0,yo),(28.7,26.6),(26.35,26.6),pad('Y1',1)],.15)
tr('OSC_IN',[pad('Y1',3),pad('C9',1)],.2); tr('OSC_OUT',[pad('Y1',1),pad('C10',1)],.2)
# --- USB pair
DP,DM='USB_DP','USB_DM'
tr(DM,[u(44),(43.6,26.8),(43.7,26.7),(48.6,26.7),(50.42,24.88),pad('U5',3)]); tr(DP,[u(45),(44.0,27.3),(44.2,27.1),(49.9,27.1),(50.22,26.78),pad('U5',1)])
tr(DM,[pad('U5',3),pad('U5',4),(54.55,24.88),(54.7,25.03),(54.7,26.27),(54.85,26.42),(55.95,26.42)],.2); tr(DM,[(54.7,25.42),(55.95,25.42)],.2)
tr(DP,[pad('U5',1),pad('U5',6),(55.0,26.78),(55.14,26.92),(56.9,26.92),(57.1,26.72),(57.1,26.12),(56.9,25.92),(55.95,25.92)],.2)
tr('CC1',[(55.95,24.92),(55.15,24.92),(54.33,24.1),(51.5,24.1),(50.81,23.4),pad('R53',1)],.155); tr('CC2',[(55.95,27.92),(51.6,27.92),pad('R52',1)],.155)
# --- power in
VU,VB='VBUS_USB','VBUS'
tr(VU,[(55.95,23.72),(55.0,23.72),(54.49,23.2),pad('F1',1)],.5); tr(VU,[pad('U5',5),(52.54,25.83)],.3); via(VU,52.54,25.83); tr(VU,[(55.95,28.62),(54.4,28.62)],.4); via(VU,54.4,28.62)
tr(VU,[(54.4,28.62),(52.54,26.76),(52.54,23.95),(54.49,22.0)],.5,B); via(VU,54.49,22.0)
u1,u3,u5=pad('U2',1),pad('U2',3),pad('U2',5); c42=pad('C42',1); tr(VB,[pad('F1',2),(56.45,18.6),u3],.5); tr(VB,[(56.45,17.35),(59.27,17.35),c42],.5); tr(VB,[(58.35,17.35),u1],.5)
c14=pad('C14',1); tr(V3,[u5,(58.35,12.1),c14],.5)
for x,y in((57.6,12.1),(57.6,11.5),(57.6,10.9)): via(V3,x,y); tr(V3,[(x,y),c14],.4)
# --- shell and ground legs of the USB socket
for q in((55.95,22.92),(55.95,29.42)): tr(G,[q,(56.87,21.85 if q[1]<25 else 30.49)],.4)
# --- secure chip centre pad
ex,ey=pad('U6',21); [via(G,ex+i,ey+j) for i in(-.6,.6) for j in(-.6,.6)]
OFF[:]=[0,0]
ex,ey=pad('U10',49); [via(G,ex+i,ey+j) for i in(-1.6,0,1.6) for j in(-1.6,0,1.6)]
ex,ey=pad('U7',9); [via(G,ex+i,ey+j) for i in(-1.5,-.5,.5,1.5) for j in(-1,0,1)]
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
def reserved(x,y): m=max(abs(x-P['U1'][5]),abs(y-P['U1'][6])); return 4.6<m<7.3
for p in sorted(pads,key=lambda p:(p[7]!='U3',p[7])):
    n,c=p[0],p[9]
    if n not in(V3,G,WV) or p[6] or p[7] in('U1','J1') or (p[7],p[8]) in(('U6','21'),('U7','9'),('U10','49')) or (p[7],p[8]) in(('BT1','2'),('C15','1'),('U6','12'),('C14','1'),('C15','2'),('C11','2'),('U2','5')): continue
    if any(v[0]==n and math.dist(v[1:],c)<.9 and trok(n,c,v[1:],.25) for v in vias):
        v=min((v for v in vias if v[0]==n),key=lambda v:math.dist(v[1:],c)); tr(n.lstrip('/'),[c,v[1:]]); continue
    q=lambda z:math.dist(z,c)+(1.0 if reserved(*z) else 0)
    best=next(((0,*z) for z in sorted(((round(c[0],1)+i*.1,round(c[1],1)+j*.1) for i in range(-30,31) for j in range(-30,31)),key=q) if q(z)<3.2 and viaok(n,*z) and trok(n,c,z,.25)),None)
    if best: via(n.lstrip('/'),best[1],best[2]); tr(n.lstrip('/'),[c,best[1:]])
    else: print('NO VIA',p[7],p[8],n)
# --- signals: rip-up router
g=.1; nx,ny=int(W/g)+1,int(H/g)+1; gx,gy=np.meshgrid(np.arange(nx)*g,np.arange(ny)*g)
rects=lambda p:np.hypot(np.maximum(np.maximum(p[1]-gx,0),gx-p[3]),np.maximum(np.maximum(p[2]-gy,0),gy-p[4]))
def sd(a,c):
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy or 1; t=np.clip(((gx-a[0])*dx+(gy-a[1])*dy)/L,0,1); return np.hypot(gx-a[0]-t*dx,gy-a[1]-t*dy)
edge=(gx<.4)|(gy<.4)|(gx>W-.4)|(gy>H-.4)|((gx>W-2.2)&(gy>26.2)&(gy<42.2))|((gx<2.2)&(gy>12.2)&(gy<27.8)); 
for h in holes: edge|=np.hypot(gx-h[0],gy-h[1])<3.4
PD=[(p,rects(p)) for p in pads]; TD=[(t,sd(t[2],t[3])-t[4]/2) for t in tracks]; VDs=[(v,np.hypot(gx-v[1],gy-v[2])-VD/2) for v in vias]; e=1e-6
def masks(n):
    f=edge.copy(); k=edge.copy(); v=edge.copy()|(gx<.7)|(gy<.7)|(gx>W-.7)|(gy>H-.7)
    for p,d in PD:
        if p[0]!=n: m=d<TW/2+CL-e; f|=m; v|=d<VD/2+CL-e; k|=m if p[6] else False
        else: v|=d<VD/2+.05
    for t,d in TD:
        if t[0]!=n: (f if t[1]==F else k).__ior__(d<TW/2+CL-e); v|=d<VD/2+CL-e
    for q,d in VDs:
        m=d<TW/2+CL-e
        if q[0]!=n: f|=m; k|=m
        v|=d<VD/2+(CL if q[0]!=n else .1)-e
    return f,k,v
nets={}
for p in pads:
    if p[0][0]!='/' and p[0] not in(): continue
    if p[0] in('/VLX','/VDD11','/OSC_IN','/OSC_OUT','/USB_DP','/USB_DM','/CC1','/CC2','/VBUS','/VBUS_USB'): continue
    if p[0]==WV and (p[7],p[8]) not in(('J8','1'),('JP5','2'),('R109','1')): continue   # the rest reach the island by vias
    nets.setdefault(p[0],[]).append(p)
links=[]
for n,ps in nets.items():
    done=[ps[0]]; rest=ps[1:]
    while rest:
        q,a=min(((q,a) for q in rest for a in done),key=lambda z:math.dist(z[0][9],z[1][9])); links.append((n,q,a)); done.append(q); rest.remove(q)
cell=lambda c:(int(round(c[1]/g)),int(round(c[0]/g)))
ids={n:i for i,n in enumerate(nets)}; data=f'{nx} {ny} {len(links)} {g} 12\n'.encode()
for n,q,a in links:
    f,k,v=masks(n); iy,ix=cell(q[9]); go=np.zeros_like(f); ay,ax=cell(a[9]); go[ay,ax]=1; f[iy,ix]=f[ay,ax]=0; o=go if a[6] else np.zeros_like(go)
    data+=f'{ids[n]} {iy*nx+ix}\n'.encode()+b''.join(m.astype(np.uint8).tobytes() for m in(f,k,v,go,o))
cF=np.full((ny,nx),10,np.uint8); cB=cF.copy(); ox,oy=gx-DX,gy-DY; cF[(ox>24.5)&(ox<30.4)&(oy>23.6)&(oy<29.8)]=60; cB[(ox>25)&(ox<30)&(oy>25)&(oy<28.5)]=40
cB[(ox>43)&(ox<50.6)&(oy>25.6)&(oy<28)]=14; cF[(ox>37.5)&(ox<43)&(oy>13)&(oy<18.5)]=60
PR=[]
def run(seed):
    j=np.kron(np.random.default_rng(seed).integers(0,1+2*seed,(2,ny//30+1,nx//30+1),dtype=np.uint8),np.ones((1,30,30),np.uint8))[:,:ny,:nx]; p_=subprocess.Popen(['./pathfind',str(TW),str(CL),str(VD),'40'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE); PR.append(p_)
    o_,e_=p_.communicate(data+(cF+j[0]).tobytes()+(cB+j[1]).tobytes()); return int(e_.decode().split()[-1]),seed,0,o_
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
exec(open('tools/silk5c.py').read())
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save('v5c/HSM5c.kicad_pcb'); print('tracks',len(tracks),'vias',len(vias))
