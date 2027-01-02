"""Makes the finished ball board easier to etch and drill, without changing any connection. Ran once, on 2 January 2027, after add_cable6b.py:
  python hsm-board-v6/ball/scripts/roomier6b.py hsm-board-v6/ball/kicad/HSM6B.kicad_pcb
PCBWay's advanced table stops at 4 mil (0.1016 mm) for tracks and gaps; the board was drawn at 0.100. What it does:
- Nudges the 0.100 mm tracks apart, by 0.06 mm at most. Holes, pins, the memory and flash wires and the USB pairs stay where they are.
- Makes those tracks 0.127 mm (5 mil) wherever every gap can also be 0.127, and 0.102 mm elsewhere.
- Widens the copper rings round the small holes to 0.15 mm where there is room, and to 0.1275 mm elsewhere.
- Gives the USB sockets' legs 0.254 mm rings, and brings small printed labels up to 0.8 mm tall with 0.15 mm lines."""
import sys,math,collections,pcbnew
mm,MM=pcbnew.ToMM,pcbnew.FromMM; path=sys.argv[1]; b=pcbnew.LoadBoard(path); LAY=(pcbnew.F_Cu,pcbnew.B_Cu)
THIN,GAP,WIDE,FAR=.102,.1026,.127,.06
T=[t for t in b.GetTracks() if t.Type()==pcbnew.PCB_TRACE_T]; VIA=[t for t in b.GetTracks() if t.Type()==pcbnew.PCB_VIA_T]; PAD=[p for f in b.GetFootprints() for p in f.Pads()]
xy=lambda p:(mm(p.x),mm(p.y)); MOVE=[t for t in T if t.GetWidth()<=MM(.1001)]; KEEP=[t for t in T if t.GetWidth()>MM(.1001)]
for t in KEEP:   # the core supply passes holes at 0.100 mm. Its copper area carries most of the current
    if t.GetNetname()=='/VCORE' and t.GetLayer()==pcbnew.B_Cu and abs(mm(t.GetWidth())-.15)<.001: t.SetWidth(MM(.14))
for v in VIA: v.SetDrill(MM(.2))
def near(p,a,c):
    dx,dy=c[0]-a[0],c[1]-a[1]; L=dx*dx+dy*dy; u=max(0,min(1,((p[0]-a[0])*dx+(p[1]-a[1])*dy)/L)) if L else 0
    x,y=p[0]-a[0]-u*dx,p[1]-a[1]-u*dy; return math.hypot(x,y),u,x,y
# 1. nodes: where tracks of one net meet. A node that touches a pin, a hole or a fixed track stays
S=[]; seen=set()
by=collections.defaultdict(list)
for t in MOVE: by[t.GetNetCode(),t.GetLayer()].append((xy(t.GetStart()),xy(t.GetEnd())))
fixedpt=set()
for (n,l),q in by.items():
    hold=[v for v in VIA if v.GetNetCode()==n]; pads=[p for p in PAD if p.GetNetCode()==n and p.IsOnLayer(l)]; old=[t for t in KEEP if t.GetNetCode()==n and t.GetLayer()==l]
    pts={p for s in q for p in s}
    for p in pts:
        P=pcbnew.VECTOR2I(MM(p[0]),MM(p[1]))
        if any(v.HitTest(P) for v in hold) or any(x.HitTest(P) for x in pads) or any(t.HitTest(P) for t in old): fixedpt.add((n,l,p))
    for a,c in q:   # cut where another track's end lies on this one, and every millimetre
        cut=[]
        for p in pts:
            if p in(a,c): continue
            d,u,_,_=near(p,a,c)
            if d<.03 and 0<u<1: fixedpt.add((n,l,p)); cut+= [(u,p)] if d<.0015 else []
        L=math.dist(a,c); k=int(L); cut+=[(i/(k+1),(a[0]+(c[0]-a[0])*i/(k+1),a[1]+(c[1]-a[1])*i/(k+1))) for i in range(1,k+1)]
        ch=[a]+[p for _,p in sorted(cut)]+[c]
        for p,r in zip(ch,ch[1:]):
            e=(n,l,*sorted((p,r)))
            if p!=r and e not in seen: seen.add(e); S.append((n,l,p,r))
ID={}; X=[]; M=[]
def node(n,l,p):
    k=(n,l,p)
    if k not in ID: ID[k]=len(X); X.append(list(p)); M.append(0 if k in fixedpt else 1)
    return ID[k]
S=[(n,l,node(n,l,p),node(n,l,r)) for n,l,p,r in S]; X0=[tuple(p) for p in X]
# 2. things that don't move: ((a,b) line, half width, net, layer)
O=[]
for t in KEEP: O.append((xy(t.GetStart()),xy(t.GetEnd()),mm(t.GetWidth())/2,t.GetNetCode(),t.GetLayer()))
for v in VIA:
    for l in LAY: p=xy(v.GetPosition()); O.append((p,p,mm(v.GetWidth(l))/2+.003,v.GetNetCode(),l))
for p in PAD:
    for l in LAY:
        if p.IsOnLayer(l):
            poly=pcbnew.SHAPE_POLY_SET(); p.TransformShapeToPolygon(poly,l,0,MM(.002),pcbnew.ERROR_OUTSIDE)
            o=poly.Outline(0); q=[xy(o.CPoint(i)) for i in range(o.PointCount())]
            O+=[(c,e,0,p.GetNetCode(),l) for c,e in zip(q,q[1:]+q[:1])]
        elif p.GetAttribute()==pcbnew.PAD_ATTRIB_NPTH: c=xy(p.GetPosition()); O.append((c,c,mm(p.GetDrillSize().x)/2+.1,-1,l))
cell=collections.defaultdict(list); R=.25
def cells(a,c,r):
    return [(i,j) for i in range(math.floor(min(a[0],c[0])-r),math.floor(max(a[0],c[0])+r)+1) for j in range(math.floor(min(a[1],c[1])-r),math.floor(max(a[1],c[1])+r)+1)]
for k,o in enumerate(O):
    for c in cells(o[0],o[1],0): cell[o[4],c].append(~k)
for k,s in enumerate(S):
    for c in cells(X[s[2]],X[s[3]],0): cell[s[1],c].append(k)
def close(a,c,e,f):
    """Nearest points of two lines: distance, place on each, direction from the second to the first."""
    best=None
    for p,q,r,flip,u in((a,e,f,0,0.),(c,e,f,0,1.),(e,a,c,1,0.),(f,a,c,1,1.)):
        d,v,x,y=near(p,q,r)
        if best is None or d<best[0]: best=(d,u,v,x,y) if not flip else (d,v,u,-x,-y)
    return best
PAIR=[]; done=set()
for k,s in enumerate(S):
    a,c=X[s[2]],X[s[3]]
    for q in {q for z in cells(a,c,R+.2) for q in cell[s[1],z]}:
        if q>=0:
            if q<=k or S[q][0]==s[0]: continue
            e,f,h=X[S[q][2]],X[S[q][3]],None
        else:
            o=O[~q]
            if o[3]==s[0]: continue
            e,f,h=o[0],o[1],o[2]
        if close(a,c,e,f)[0]<R+(h or 0)+.13: PAIR.append((k,q,h))
print(len(MOVE),'thin tracks',len(S),'pieces',sum(M),'loose points',len(PAIR),'pairs')
def push(w,g,stiff,rounds):
    for it in range(rounds):
        bad=0
        for k,q,h in PAIR:
            i,j=S[k][2],S[k][3]
            if h is None: m,n=S[q][2],S[q][3]; e,f=X[m],X[n]; need=w+g
            else: m=None; e,f=O[~q][0],O[~q][1]; need=w/2+h+g
            d,u,v,x,y=close(X[i],X[j],e,f)
            if d>=need-1e-5: continue
            bad+=1
            if d<1e-6: continue
            W=[(i,(1-u)*M[i],1),(j,u*M[j],1)]+([(m,(1-v)*M[m],-1),(n,v*M[n],-1)] if m is not None else []); t=sum(z[1]**2 for z in W)
            if t<1e-4: continue
            s=min((need-d)*stiff/t,.05)
            for z,z1,sg in W:
                if z1:
                    X[z][0]+=sg*s*z1*x/d; X[z][1]+=sg*s*z1*y/d; ax,ay=X[z][0]-X0[z][0],X[z][1]-X0[z][1]; r=math.hypot(ax,ay)
                    if r>FAR: X[z][0]=X0[z][0]+ax*FAR/r; X[z][1]=X0[z][1]+ay*FAR/r
        if not bad: break
    return bad
print('still under 5 mil',push(WIDE,WIDE+.001,.25,60)); print('still under 4 mil',push(THIN,GAP+.0006,.9,250))
# 3. widths: 5 mil only where all gaps round the piece are 5 mil as well
Wd=[THIN]*len(S); adj=collections.defaultdict(list)
for k,q,h in PAIR:
    adj[k].append((q,h))
    if h is None: adj[q].append((k,h))
def clear(k,w):
    r=9
    for q,h in adj[k]:
        e,f=(X[S[q][2]],X[S[q][3]]) if h is None else O[~q][:2]
        r=min(r,close(X[S[k][2]],X[S[k][3]],e,f)[0]-w/2-(Wd[q]/2 if h is None else h))
    return r
for w in(.11,.118,WIDE):
    for k in range(len(S)):
        if clear(k,w)>=(w if w<WIDE else WIDE): Wd[k]=w
print('widths',collections.Counter(Wd),'moved at most',round(max(math.dist(p,q) for p,q in zip(X,X0)),3))
worst=sorted(((round(clear(k,Wd[k]),4),b.FindNet(S[k][0]).GetNetname(),tuple(round(v,2) for v in X[S[k][2]])) for k in range(len(S))))[:12]; print('tightest',worst)
net={t.GetNetCode():t.GetNet() for t in MOVE}
for t in MOVE: b.Delete(t)
for k,(n,l,i,j) in enumerate(S):
    t=pcbnew.PCB_TRACK(b); t.SetStart(pcbnew.VECTOR2I(MM(X[i][0]),MM(X[i][1]))); t.SetEnd(pcbnew.VECTOR2I(MM(X[j][0]),MM(X[j][1]))); t.SetWidth(MM(Wd[k])); t.SetLayer(l); t.SetNet(net[n]); b.Add(t)
# 4. rings
shp=collections.defaultdict(list)
for t in b.GetTracks():
    for l in LAY:
        if t.Type()==pcbnew.PCB_VIA_T or t.GetLayer()==l: shp[l].append((t.GetNetCode(),t))
for p in PAD:
    for l in LAY:
        if p.IsOnLayer(l): shp[l].append((p.GetNetCode(),p))
def room(v,d,g):
    c=v.GetPosition(); q=pcbnew.SHAPE_CIRCLE(c,MM(d/2)); bb=pcbnew.BOX2I(c,pcbnew.VECTOR2I(0,0)); bb.Inflate(MM(d/2+g))
    return not any(n!=v.GetNetCode() and o.GetBoundingBox().Intersects(bb) and o.GetEffectiveShape(l).Collide(q,MM(g)) for l in LAY for n,o in shp[l])
ring=collections.Counter()
for v in VIA:
    w=mm(v.GetWidth(pcbnew.F_Cu)); h=mm(v.GetDrillValue()); c=v.GetPosition()
    if w<.499:
        alone=all(math.dist(xy(c),xy(o.GetPosition()))>=.85 for o in VIA if o.GetNetCode()!=v.GetNetCode())   # leaves the inner layers whole between holes
        for d,g in((.5,WIDE),(.455,.1018)):
            if d-h>=.3-1e-6 and not alone: continue
            if room(v,d,g): v.SetWidth(MM(d)); w=d; break
    ring[round((w-h)/2,3)]+=1
print('rings',ring)
# 5. USB legs and labels
LABEL={('LOADER',101):(.4,-.3,.65),('MISO',96):(0,0,.6),('MOSI',96):(0,0,.6),('W72',103):(-.2,0,.65),('GREEN',85):(0,-.1,.5),('RED',85):(.3,-.25,.65)}   # shift right, shift down, letter width
for f in b.GetFootprints():
    if f.GetReference() in('J1','J4'):
        for p in f.Pads():
            if p.GetAttribute()==pcbnew.PAD_ATTRIB_PTH: s,d=p.GetSize(),p.GetDrillSize(); p.SetSize(pcbnew.VECTOR2I(d.x+MM(.508),d.y+MM(.508)))
for d in b.GetDrawings():
    if d.GetClass()=='PCB_TEXT' and d.GetLayer() in(pcbnew.F_SilkS,pcbnew.B_SilkS):
        if d.GetTextHeight()<MM(.8): d.SetTextSize(pcbnew.VECTOR2I(MM(.75),MM(.8)))
        if d.GetTextThickness()<MM(.15): d.SetTextThickness(MM(.15))
        x,y,w=LABEL.get((d.GetText(),round(mm(d.GetPosition().y))),(0,0,0))
        if w: d.Move(pcbnew.VECTOR2I(MM(x),MM(y))); d.SetTextSize(pcbnew.VECTOR2I(MM(w),MM(.8)))
for z in b.Zones(): z.UnFill()
pcbnew.SaveBoard(path,b); b=pcbnew.LoadBoard(path); b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); pcbnew.SaveBoard(path,b)
