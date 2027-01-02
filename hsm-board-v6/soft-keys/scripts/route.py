"""Cable fan-out, tracks, ground and labels. Runs after place.py, with pathfind built beside it: python3 route.py <kicad folder> [first seed]"""
import sys,math,subprocess; HERE=__import__('os').path.dirname(__import__('os').path.abspath(__file__)); sys.path.insert(0,HERE)
import pcbnew,numpy as np
from design import J2, P,V as V3,G,W,H,HOLES,NAME
DX=DY=0
F,B=pcbnew.F_Cu,pcbnew.B_Cu; mm=pcbnew.FromMM; T=pcbnew.ToMM; X0,Y0=40.0,110.0; OFF=[DX,DY]  # version 5 routes below are in version 5 positions
XY=lambda x,y:pcbnew.VECTOR2I(mm(round(X0+x,4)),mm(round(Y0-y,4)))
b=pcbnew.LoadBoard(sys.argv[1]+'/'+NAME+'.kicad_pcb'); at=lambda p:(T(p.x)-X0,Y0-T(p.y))
tracks=[];vias=[];TW,CL,VD=(.25,.2,.6) if True else (.15,.15,.5)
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
        net=p.GetNetname() if p.GetNetCode() else f'*{len(pads)}'
        pads.append((net,min(x0,x1),min(y0,y1),max(x0,x1),max(y0,y1),p.IsOnLayer(F),th,f.GetReference(),p.GetNumber(),at(p.GetPosition())))
def pad(r,n): q=[p[9] for p in pads if p[7]==r and p[8]==str(n)][0]; return (q[0]-OFF[0],q[1]-OFF[1])
# --- the cable connector: signals leave the pin row on the back, run right in steps, and come up through holes just below the connector's pads
hx0,hy=P['J1'][5],P['J1'][6]; cx,cy=J2; pady=cy-2.5; viay=pady-2.1
for k,n in enumerate(('KEY_LED','K1A','K1B','K2A','K2B','K3A','ROW1','ROW2','ROW3','ROW4','BTN_OK')):   # the twelfth is ground
    hx=hx0+2.54*k; vx=cx+.8*(k-5.5); px=cx+.5*(k-5.5); y=hy-1.075-.3*(10-k)
    tr(n,[(vx,viay),(vx,pady-abs(vx-px)-.1),(px,pady-.1),(px,pady+.3)],.15); tr(n,[(hx,hy),(hx,y),(vx,y),(vx,viay)],.15,B); via(n,vx,viay)
px=cx+2.75; tr(G,[(px,pady+.25),(px+1.9,pady+.25)],.15); via(G,px+1.9,pady+.25)
EP={'TPM32':'33','W72':'49'}.get(NAME)
if EP: [via(G,P['U1'][5]+i,P['U1'][6]+j) for i in(-1,0,1) for j in(-1,0,1)]
# --- every other 3.3 V and ground pad drops straight to its plane
def segd(px,py,a,c):
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy; t=max(0,min(1,((px-a[0])*dx+(py-a[1])*dy)/L)) if L else 0; return math.hypot(px-a[0]-t*dx,py-a[1]-t*dy)
rd=lambda x,y,p:math.hypot(max(p[1]-x,0,x-p[3]),max(p[2]-y,0,y-p[4]))
holes=list(HOLES)
def viaok(n,x,y,own=.32):
    if not(.7<x<W-.7 and .7<y<H-.7) or any(math.dist((x,y),h)<3.6 for h in holes): return False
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
def reserved(x,y): return False
for p in sorted(pads,key=lambda p:(p[7]!='U3',p[7])):
    n,c=p[0],p[9]
    if n!=G or p[6] or not p[5] or (p[7]=='J2' and p[8]=='1') or (p[7]=='U1' and p[8]==EP): continue
    if any(v[0]==n and math.dist(v[1:],c)<.9 and trok(n,c,v[1:],.25) for v in vias):
        v=min((v for v in vias if v[0]==n),key=lambda v:math.dist(v[1:],c)); tr(n,[c,v[1:]]); continue
    q=lambda z:math.dist(z,c)+(1.0 if reserved(*z) else 0)
    best=next(((0,*z) for z in sorted(((round(c[0],1)+i*.1,round(c[1],1)+j*.1) for i in range(-30,31) for j in range(-30,31)),key=q) if q(z)<3.2 and viaok(n,*z) and trok(n,c,z,.25)),None)
    if best: via(n,best[1],best[2]); tr(n,[c,best[1:]])
    else: print('NO VIA',p[7],p[8],n)
# --- signals: rip-up router
g=.2 if True else .1; nx,ny=int(W/g)+1,int(H/g)+1; gx,gy=np.meshgrid(np.arange(nx)*g,np.arange(ny)*g)
rects=lambda p:np.hypot(np.maximum(np.maximum(p[1]-gx,0),gx-p[3]),np.maximum(np.maximum(p[2]-gy,0),gy-p[4]))
def sd(a,c):
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy or 1; t=np.clip(((gx-a[0])*dx+(gy-a[1])*dy)/L,0,1); return np.hypot(gx-a[0]-t*dx,gy-a[1]-t*dy)
edge=(gx<.4)|(gy<.4)|(gx>W-.4)|(gy>H-.4); 
for h in holes: edge|=np.hypot(gx-h[0],gy-h[1])<3.4
PD=[(p,rects(p)) for p in pads]; TD=[(t,sd(t[2],t[3])-t[4]/2) for t in tracks]; VDs=[(v,np.hypot(gx-v[1],gy-v[2])-VD/2) for v in vias]; e=1e-6
def masks(n):
    f=edge.copy(); k=edge.copy(); v=edge.copy()|(gx<.7)|(gy<.7)|(gx>W-.7)|(gy>H-.7)
    for p,d in PD:
        if p[0]!=n: m=d<TW/2+CL-e; v|=d<VD/2+CL-e; f|=m&(p[5] or p[6]); k|=m&(p[6] or not p[5])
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
    if p[0][0]!='/' and p[0]!=V3: continue
    if p[7]!='J2': nets.setdefault(p[0],[]).append(p)
links=[]
for n,ps in nets.items():
    done=[ps[0]]; rest=ps[1:]
    while rest:
        q,a=min(((q,a) for q in rest for a in done),key=lambda z:math.dist(z[0][9],z[1][9])); links.append((n,q,a)); done.append(q); rest.remove(q)
for q_ in {'TPM32':[('C3','2')]}.get(NAME,[]):   # a ground pad the tracks would cut off gets a track of its own
    links.append((G,next(p for p in pads if p[7:9]==q_),next(p for p in pads if p[7:9]==('J1','9')))); nets.setdefault(G,[])
cell=lambda c:(int(round(c[1]/g)),int(round(c[0]/g)))
ids={n:i for i,n in enumerate(nets)}; data=f'{nx} {ny} {len(links)} {g} 12\n'.encode()
for n,q,a in links:
    f,k,v=masks(n); iy,ix=cell(q[9]); go=np.zeros_like(f); ay,ax=cell(a[9]); go[ay,ax]=1; z=np.zeros_like(go); s=0 if q[5] else nx*ny; (f if q[5] else k)[iy,ix]=0; (f if a[5] else k)[ay,ax]=0; o=go if a[6] or not a[5] else z; go=go if a[5] else z
    data+=f'{ids[n]} {iy*nx+ix+s}\n'.encode()+b''.join(m.astype(np.uint8).tobytes() for m in(f,k,v,go,o))
cF=np.full((ny,nx),10,np.uint8); cB=cF.copy()
cB[:]=16
if EP: cB[(abs(gx-P['U1'][5])<4.6)&(abs(gy-P['U1'][6])<4.6)]=120
def run(seed):
    j=np.kron(np.random.default_rng(seed).integers(0,1+2*seed,(2,ny//30+1,nx//30+1),dtype=np.uint8),np.ones((1,30,30),np.uint8))[:,:ny,:nx]; r=subprocess.run(['/tmp/pathfind',str(TW),str(CL),str(VD),'40'],input=data+(cF+j[0]).tobytes()+(cB+j[1]).tobytes(),capture_output=True)
    return int(r.stderr.decode().split()[-1]),len(r.stdout),seed,r.stdout
from concurrent.futures import ThreadPoolExecutor
rs=list(ThreadPoolExecutor(3).map(run,range(int(sys.argv[2]) if len(sys.argv)>2 else 0,6))); print('router conflicts by seed',[q[0] for q in rs]); rs=min(rs)[3]
N=nx*ny; seen=set(); nk=lambda n:n if n in(V3,G) else n[1:]
for (n,q,a),line in zip(links,rs.decode().split('\n')):
    p=[int(z) for z in line.split()[1:]]
    if not p: print('UNROUTED',n,q[7],a[7]); continue
    pt=lambda z:(round((z%N)%nx*g,3),round((z%N)//nx*g,3)); s=[pt(z) for z in p]; l=[z//N for z in p]
    tr(nk(n),[q[9],s[0]],TW,(F,B)[l[0]]); tr(nk(n),[s[-1],a[9]],TW,(F,B)[l[-1]]); i=0
    while i<len(p)-1:
        if l[i]!=l[i+1]:
            if (n,s[i]) not in seen: seen.add((n,s[i])); via(nk(n),*s[i])
            i+=1; continue
        j=i+1; d=(round(s[j][0]-s[i][0],3),round(s[j][1]-s[i][1],3))
        while j<len(p)-1 and l[j+1]==l[i] and (round(s[j+1][0]-s[j][0],3),round(s[j+1][1]-s[j][1],3))==d: j+=1
        tr(nk(n),[s[i],s[j]],TW,(F,B)[l[i]]); i=j
# --- planes
def zone(l,n,pr):
    z=pcbnew.ZONE(b); z.SetLayer(l); z.SetNet(b.FindNet(n)); z.SetLocalClearance(mm(.2)); z.SetMinThickness(mm(.2)); z.SetThermalReliefGap(mm(.2)); z.SetThermalReliefSpokeWidth(mm(.3)); z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    o=z.Outline(); o.NewOutline(); [o.Append(XY(x,y)) for x,y in((.4,.4),(W-.4,.4),(W-.4,H-.4),(.4,H-.4))]; b.Add(z)
for l,n in((F,G),(B,G)): zone(l,n,0)
def stitch():
    k=0
    for y in np.arange(1.2,H-1,.4):
        for x in np.arange(1.2,W-1,.4):
            x,y=round(float(x),2),round(float(y),2)
            if all(math.dist((x,y),v[1:])>(8 if True else 2.6) for v in vias if v[0]==G) and viaok(G,x,y): via(G,x,y); k+=1
    print('stitching vias',k)
stitch()
# --- labels
def st(t,x,y,s=.8,rot=0,l=pcbnew.F_SilkS):
    q=pcbnew.PCB_TEXT(b); q.SetText(t); q.SetPosition(XY(x,y)); q.SetLayer(l); q.SetTextSize(pcbnew.VECTOR2I(mm(s),mm(s))); q.SetTextThickness(mm(max(.1,s*.15))); q.SetTextAngleDegrees(rot); q.SetMirrored(l==pcbnew.B_SilkS); b.Add(q)
exec(open(HERE+'/silk.py').read())
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(sys.argv[1]+'/'+NAME+'.kicad_pcb'); print('tracks',len(tracks),'vias',len(vias))

# --- drop stitching vias that ended up on cut-off pieces of ground, and report any ground pad that did
def pieces():
    r=[]
    for z in b.Zones():
        ps=z.GetFilledPolysList(z.GetLayer()); r+=[(z.GetLayer(),ps.Outline(i)) for i in range(ps.OutlineCount())]
    return r
for turn in range(4):
    L=pieces(); par=list(range(len(L)))
    def f(i):
        while par[i]!=i: i=par[i]
        return i
    gv=[t_ for t_ in b.GetTracks() if t_.GetClass()=='PCB_VIA' and t_.GetNetname()==G]; hit=lambda pt,th=True,l=None:[i for i,(ly,o) in enumerate(L) if (th or ly==l) and (o.Collide(pt,pcbnew.FromMM(.8)) if th else o.PointInside(pt))]   # .8: inside a pin row pad, where only the spokes reach
    lay=lambda o:B if isinstance(o,tuple) and not o[5] else F
    pts=[(v_.GetPosition(),v_,True) for v_ in gv]+[(XY(*p[9]),p,p[6]) for p in pads if p[0]==G]
    for q,o,th in pts:
        h=hit(q,th,lay(o))
        for i in h[1:]: par[f(i)]=f(h[0])
    big=f(max(range(len(L)),key=lambda i:abs(L[i][1].Area()) if L[i][0]==B else 0)); bad=[]
    for q,o,th in pts:
        h=hit(q,th,lay(o))
        if not h or f(h[0])!=big:
            if isinstance(o,tuple): print('GROUND PAD CUT OFF',o[7:9])
            elif not any(p[0]==G and math.dist(p[9],at(q))<1.3 for p in pads): bad.append(o)
    print('stray vias',len(bad)); [b.Delete(v_) for v_ in bad]; pcbnew.ZONE_FILLER(b).Fill(b.Zones())
    if not bad: break
b.Save(sys.argv[1]+'/'+NAME+'.kicad_pcb')
