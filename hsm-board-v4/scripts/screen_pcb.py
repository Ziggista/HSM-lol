"""Add the optional screen group and second button to the version 4 board, and route it.
Runs inside the KiCad 9 container after screen_sch.py: python3 tools/screen_pcb.py"""
import pcbnew,json,math,os,sys,subprocess
OUT=sys.argv[1]; VC,BC,ZW=(float(x) for x in sys.argv[2:5])   # via cost, back-layer cost, extra cost round the main chip
F_,B_=pcbnew.F_Cu,pcbnew.B_Cu; mm=pcbnew.FromMM; T=pcbnew.ToMM; V=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y)); G='GND'; V3='+3V3'
b=pcbnew.LoadBoard('v4base/RP2354.kicad_pcb'); paths=json.load(open('screenpaths.json')); LIB=OUT+'/hsm.pretty'; FP='/usr/share/kicad/footprints/'
def net(n):
    r=b.FindNet(n)
    if r is None or r.GetNetCode()==0: b.Add(pcbnew.NETINFO_ITEM(b,n)); r=b.FindNet(n)
    return r
# --- Molex 503480-0800, pads from drawing SD-503480-001 rev J1: ribbon enters from below, circuit 1 on the left
def line(f,l,w,*p):
    for a,c in zip(p,p[1:]):
        s=pcbnew.PCB_SHAPE(f); s.SetShape(pcbnew.SHAPE_T_SEGMENT); s.SetLayer(l); s.SetWidth(mm(w)); s.SetStart(V(*a)); s.SetEnd(V(*c)); f.Add(s)
f=pcbnew.FOOTPRINT(b); f.SetFPID(pcbnew.LIB_ID('hsm','Molex_503480-0800')); f.SetReference('REF**'); f.SetValue('503480-0800'); f.SetAttributes(pcbnew.FP_SMD)
f.SetLibDescription('Molex 503480-0800, 8-way 0.5 mm FPC, contacts top and bottom, back flip, 1.0 mm high; pads per drawing SD-503480-001 rev J1')
def pad(n,x,y,w,h):
    p=pcbnew.PAD(f); p.SetNumber(n); p.SetAttribute(pcbnew.PAD_ATTRIB_SMD); p.SetShape(pcbnew.PAD_SHAPE_RECT); p.SetSize(V(w,h)); l=pcbnew.LSET(); [l.AddLayer(q) for q in(pcbnew.F_Cu,pcbnew.F_Mask,pcbnew.F_Paste)]; p.SetLayerSet(l); f.Add(p); p.SetFPRelativePosition(V(x,y))
OY=1.825   # centre of the 3.65 mm deep land pattern
for i in range(8): pad(str(i+1),-1.75+.5*i,.35-OY,.3,.7)
for x in(-2.54,2.54): pad('9',x,3.0-OY,.3,1.0)
line(f,pcbnew.F_CrtYd,.05,(-3.1,-2.5),(3.1,-2.5),(3.1,2.1),(-3.1,2.1),(-3.1,-2.5))
line(f,pcbnew.F_Fab,.1,(-2.85,-1.75),(2.85,-1.75),(2.85,1.83),(-2.85,1.83),(-2.85,-1.75))
line(f,pcbnew.F_SilkS,.12,(-2.97,.3),(-2.97,-1.8),(-2.25,-1.8),(-2.25,-2.2)); line(f,pcbnew.F_SilkS,.12,(2.97,.3),(2.97,-1.8),(2.25,-1.8))
if not os.path.exists(LIB+'/Molex_503480-0800.kicad_mod'): pcbnew.FootprintSave(LIB,f)
NEWP=[]
def put(lib,name,ref,val,x,y,rot,nets,mpn,ref_at,dup=None):
    if dup: f=pcbnew.Cast_to_FOOTPRINT(b.FindFootprintByReference(dup).Duplicate())
    else: f=pcbnew.FootprintLoad(LIB if lib=='hsm' else FP+lib+'.pretty',name); f.SetFPID(pcbnew.LIB_ID(lib,name))
    f.SetReference(ref); f.SetValue(val); f.SetPosition(V(x,y)); b.Add(f); f.SetOrientationDegrees(rot); f.SetPath(pcbnew.KIID_PATH('/'+paths[ref]))
    f.SetField('MPN',mpn); f.GetFieldByName('MPN').SetVisible(False)
    for p in f.Pads():
        if p.GetNumber() in nets: p.SetNet(net(nets[p.GetNumber()]))
        NEWP.append((ref,p))
    R=f.Reference(); R.SetTextSize(V(.7,.7)); R.SetTextThickness(mm(.11)); R.SetTextAngleDegrees(0); R.SetVisible(bool(ref_at))
    if ref_at: R.SetPosition(V(*ref_at))
    return f
def tr(n,pts,w,l):
    for a,c in zip(pts,pts[1:]):
        t=pcbnew.PCB_TRACK(b); t.SetStart(V(*a)); t.SetEnd(V(*c)); t.SetWidth(mm(w)); t.SetLayer(l); t.SetNet(net(n)); b.Add(t)
def via(n,x,y):
    v=pcbnew.PCB_VIA(b); v.SetPosition(V(x,y)); v.SetWidth(mm(.5)); v.SetDrill(mm(.3)); v.SetNet(net(n)); b.Add(v); return v
at=lambda p:(round(T(p.x),2),round(T(p.y),2))
# --- move the 3.3 V supply track out from under the connector
for t in list(b.GetTracks()):
    if t.GetNetname()!=V3: continue
    e={at(t.GetStart()),at(t.GetEnd())}
    if e in({(50.4,54.9),(50.4,65.8)},{(50.4,65.8),(51.2,66.6)},{(54.2,54.9),(50.4,54.9)},{(50.4,54.9)}): b.Delete(t)
    elif (51.2,66.6) in e: t.SetStart(V(53.3,66.6)); t.SetEnd(V(67.98,66.6))
tr(V3,[(54.2,54.9),(52.0,54.9)],.3,B_); via(V3,52.0,54.9); tr(V3,[(52.0,54.9),(52.0,57.0),(53.3,58.3),(53.3,66.6)],.3,F_)
# copy B's three SPI tracks under the top header give way, and are routed again below
for t in list(b.GetTracks()):
    if t.GetNetname() in('/o4','/o5','/o6') and (t.GetLayer()==B_ or T(t.GetPosition().x)<60 or T(t.GetEnd().x)<60): b.Delete(t)
# --- parts. Panel lies over x 41 to 72, y 53.4 to 71.0; its ribbon folds under from the right, tip at x = 51
put('hsm','Molex_503480-0800','J5','503480-0800',48.93+1.825,62.2,90,{'1':'/SCR_LED','2':G,'3':'/o3','4':'/o8','5':'/o11','6':'/o10','7':V3,'8':'/o9','9':G},'5034800800',(50.8,66.2))
put('Package_TO_SOT_SMD','SOT-23','Q1','AO3401A',44.2,65.3,180,{'1':'/o2','2':V3,'3':'/SCR_BL'},'AO3401A',(44.2,67.5))
put('Resistor_SMD','R_0402_1005Metric','R80','10k',45.2,62.9,0,{'1':V3,'2':'/o2'},'0402WGF1002TCE',(43.2,62.9))
put('Resistor_SMD','R_0402_1005Metric','R81','22',47.7,67.3,0,{'1':'/SCR_BL','2':'/SCR_LED'},'0402WGF220JTCE',(47.7,68.3))
put('Capacitor_SMD','C_0402_1005Metric','C80','1uF',46.4,59.6,90,{'1':V3,'2':G},'CL05A105KA5NQNC',(45.0,59.6))
put('','','SW4','NEXT',38.3,51.9,b.FindFootprintByReference('SW3').GetOrientationDegrees(),{'1':'/o19','2':G},'KMR241G LFS',None,dup='SW3')
# --- a small two-layer grid router
g=0.1; X0,Y0,NX,NY=35.2,34.0,639,381; TW,CL,VD,VH=.16,.17,.5,.3
def fill(grid,poly):
    for k in range(poly.OutlineCount()):
        o=poly.Outline(k); q=[(T(o.CPoint(i).x),T(o.CPoint(i).y)) for i in range(o.PointCount())]; ys=[p[1] for p in q]
        for j in range(max(0,int((min(ys)-Y0)/g)),min(NY,int((max(ys)-Y0)/g)+2)):
            y=Y0+j*g+1e-6; xs=sorted(ax+(y-ay)*(cx-ax)/(cy-ay) for (ax,ay),(cx,cy) in zip(q,q[1:]+q[:1]) if (ay>y)!=(cy>y))
            for a,c in zip(xs[::2],xs[1::2]):
                for i in range(max(0,math.ceil((a-X0)/g)),min(NX,int((c-X0)/g)+1)): grid[j*NX+i]=1
def poly(it,l,c): s=pcbnew.SHAPE_POLY_SET(); it.TransformShapeToPolygon(s,l,mm(c),mm(.01),pcbnew.ERROR_OUTSIDE); return s
ID=lambda it:it.m_Uuid.AsString()
pads=[p for q in b.GetFootprints() for p in q.Pads()]
gt=[t for t in b.GetTracks() if t.GetNetname()==G and t.GetClass()=='PCB_TRACK']
soft={}   # stitching vias that touch no pad and no track may give way
for t in b.GetTracks():
    if t.GetClass()=='PCB_VIA' and t.GetNetname()==G and T(t.GetDrillValue())<.31:
        p=t.GetPosition()
        if not any(q.HitTest(p) and q.GetAttribute()==pcbnew.PAD_ATTRIB_SMD and q.GetNetname()==G for q in pads) and not any(q.HitTest(p) for q in gt): soft[ID(t)]=t
zg=bytearray(NX*NY)
for z in b.Zones():
    if z.GetNetname()==V3: fill(zg,z.Outline())
def disc(gr,x,y,R):
    for j in range(max(0,int((y-R-Y0)/g)),min(NY,int((y+R-Y0)/g)+2)):
        for i in range(max(0,int((x-R-X0)/g)),min(NX,int((x+R-X0)/g)+2)):
            if math.hypot(X0+i*g-x,Y0+j*g-y)<R: gr[j*NX+i]=1
def P(ref,num,k=0): return [p for r,p in NEWP if r==ref and p.GetNumber()==num][k]
def O(ref,num): return [p for p in b.FindFootprintByReference(ref).Pads() if p.GetNumber()==num][0]
old=None; new={ID(p) for r,p in NEWP}
base=[t for t in b.GetTracks()]+[p for f in b.GetFootprints() for p in f.Pads()]
LINKS=[(P('J5','4'),old),(P('J5','5'),old),(P('J5','6'),old),(P('J5','8'),old),(P('J5','3'),old),(P('Q1','1'),old),(P('R80','2'),P('Q1','1')),(P('SW4','1'),old),(P('SW4','1',1),P('SW4','1')),
 (P('J5','1'),P('R81','2')),(P('R81','1'),P('Q1','3')),(P('J5','7'),old),(P('C80','1'),old),(P('Q1','2'),old),(P('R80','1'),P('Q1','2')),(P('J5','2'),P('J5','9',1)),
 (O('U4','2'),O('J3','6')),(O('U4','1'),O('J3','7')),(O('U4','6'),O('J3','8')),(O('R58','2'),O('U4','1'))]
# ground pads the new tracks could cut off get their own way to the main ground
GP=[('C42','2'),('C2','1'),('Y1','2'),('C36','1'),('C24','2'),('C43','2'),('J2','3'),('C5','1'),('C28','1'),('C41','1'),('C35','1'),('D1','1')]
KEEP=[]   # a sparse set of stitching vias that stay put and count as main ground
for i,t in sorted(soft.items(),key=lambda q:at(q[1].GetPosition())):
    x,y=at(t.GetPosition())
    if y>57 and x<70 and all(math.hypot(x-c,y-d)>4 for _,c,d in KEEP): KEEP.append((i,x,y))
for i,_,_ in KEEP: soft.pop(i)
MAIN={ID(O(*q)) for q in(('J3','15'),('J4','15'),('U14','61'))}|{i for i,_,_ in KEEP}
LINKS+=[(O(*q),'main') for q in GP]+[(P('C80','2'),'main')]
data=[f'{NX} {NY} {len(LINKS)} {g} {VC}\n'.encode()]
for A,Z in LINKS:
    nc=A.GetNetCode(); bl=[bytearray(NX*NY) for _ in(0,1,2)]; goal=[bytearray(NX*NY) for _ in(0,1)]; e=4
    for q in bl:
        for j in range(NY):
            if j<e or j>=NY-e: q[j*NX:(j+1)*NX]=b'\1'*NX
            else: q[j*NX:j*NX+e]=b'\1'*e; q[(j+1)*NX-e:(j+1)*NX]=b'\1'*e
    for it in base:
        if ID(it) in soft: continue
        same=it.GetNetCode()==nc
        for l,L in enumerate((F_,B_)):
            if not it.IsOnLayer(L): continue
            if same:
                if (Z is None and ID(it) not in new) or (Z=='main' and ID(it) in MAIN) or (Z not in(None,'main') and ID(it)==ID(Z)): fill(goal[l],poly(it,L,-.03))
            else: fill(bl[l],poly(it,L,CL+TW/2)); fill(bl[2],poly(it,L,CL+VD/2))
        isv=it.GetClass()=='PCB_VIA'; d=T(it.GetDrillValue()) if isv else (T(it.GetDrillSize().x) if it.GetClass()=='PAD' else 0)
        if d:
            q=it.GetPosition(); disc(bl[2],T(q.x),T(q.y),d/2+.27+VH/2)
            if not same: [disc(x,T(q.x),T(q.y),d/2+.27+TW/2) for x in bl[:2]]
        if it.GetClass()=='PAD' and it.GetAttribute()==pcbnew.PAD_ATTRIB_SMD: fill(bl[2],poly(it,F_,VD/2+.05))   # no via in a pad
    bl[1]=bytearray(x|y for x,y in zip(bl[1],zg)); q=A.GetPosition(); s=round((T(q.y)-Y0)/g)*NX+round((T(q.x)-X0)/g)
    data+=[f'{nc} {s}\n'.encode(),*map(bytes,bl),*map(bytes,goal)]
kf=bytearray(b'\x0a'*(NX*NY)); kb=bytearray(bytes([int(10*BC)])*(NX*NY))
for j in range(NY):
    for i in range(NX):
        x,y=X0+i*g,Y0+j*g
        if 70<x<81.5 and 38<y<53: kf[j*NX+i]=int(10*ZW); kb[j*NX+i]=int(10*BC*ZW)
data+=[bytes(kf),bytes(kb)]
r=subprocess.run(['tools/pathfind',str(TW),str(CL),str(VD),'60'],input=b''.join(data),capture_output=True); print(r.stderr.decode().strip().split('\n')[-1])
xy=lambda u:(round(X0+u%(NX*NY)%NX*g,3),round(Y0+u%(NX*NY)//NX*g,3))
for (A,Z),row in zip(LINKS,r.stdout.decode().split('\n')):
    path=[int(x) for x in row.split()[1:]]; n_=A.GetNetname(); N_=NX*NY
    if not path: print('FAIL',A.GetParentFootprint().GetReference(),A.GetNumber(),n_); continue
    a=path[0]; nv=0
    for m in range(1,len(path)):
        p,q=path[m-1],path[m]
        if p//N_!=q//N_:
            if a!=p: tr(n_,[xy(a),xy(p)],TW,(F_,B_)[p//N_])
            via(n_,*xy(p)); nv+=1; a=q
        elif m==len(path)-1 or path[m+1]-q!=q-p: tr(n_,[xy(a),xy(q)],TW,(F_,B_)[q//N_]); a=q
    print('ok',A.GetParentFootprint().GetReference(),A.GetNumber(),n_,round(len(path)*g,1),'vias',nv)
# --- links that share a way leave doubled holes and tracks: keep one of each, and tie near neighbours together
keys=set()
bid={ID(t) for t in base}; seen=[(at(t.GetPosition()),t.GetNetname()) for t in b.GetTracks() if ID(t) in bid and ID(t) not in soft and t.GetClass()=='PCB_VIA']
for t in [t for t in b.GetTracks() if ID(t) not in bid]:
    if t.GetClass()=='PCB_VIA':
        q=at(t.GetPosition()); n_=t.GetNetname(); near=[p for p,m_ in seen if m_==n_ and math.hypot(p[0]-q[0],p[1]-q[1])<.56]
        if near:
            b.Delete(t)
            if near[0]!=q: [tr(n_,[q,near[0]],TW,L) for L in(F_,B_)]
        else: seen.append((q,n_))
    else:
        k=(t.GetLayer(),t.GetWidth(),*sorted((at(t.GetStart()),at(t.GetEnd()))))
        if k in keys: b.Delete(t)
        keys.add(k)
# --- stitching vias that collide with anything new go, and others fill the gaps
def shapes(skip):
    o=[]
    for t in b.GetTracks():
        if ID(t) not in skip and t.GetNetname()!=G: o.append(t.GetEffectiveShape())
    for f in b.GetFootprints():
        for p in f.Pads():
            o.append(p.GetEffectiveShape(F_))
            if p.GetDrillSize().x: o.append(p.GetEffectiveHoleShape())
    return o
ob=shapes({}); gone=[]
for i,t in list(soft.items()):
    c=pcbnew.SHAPE_CIRCLE(t.GetPosition(),mm(.25))
    if any(s.Collide(c,mm(.17)) for s in ob): gone.append(at(t.GetPosition())); b.Delete(t)
pts=[at(t.GetPosition()) for t in b.GetTracks() if t.GetClass()=='PCB_VIA' and t.GetNetname()==G]; n=0
for y in [34.6+.2*i for i in range(184)]:
    for x in [35.8+.2*i for i in range(312)]:
        if any(math.hypot(x-a,y-c)<2.5 for a,c in gone) and all(math.hypot(x-a,y-c)>1.5 for a,c in pts):
            c=pcbnew.SHAPE_CIRCLE(V(x,y),mm(.25))
            if not any(s.Collide(c,mm(.2)) for s in ob): via(G,x,y); pts.append((x,y)); n+=1
vs=[(at(t.GetPosition()),t,t.GetNetname()) for t in b.GetTracks() if t.GetClass()=='PCB_VIA']; dead=set()
for i,(p,t,m_) in enumerate(vs):
    for q,u,k_ in vs[:i]:
        if m_==k_ and ID(u) not in dead and ID(t) not in dead and math.hypot(p[0]-q[0],p[1]-q[1])<.56:
            dead.add(ID(t))
            if p!=q: [tr(m_,[p,q],TW,L) for L in(F_,B_)]
for p,t,m_ in vs:
    if ID(t) in dead: b.Delete(t)
print('stitching removed',len(gone),'added',n)
# --- printing
def st(t,x,y,sz=.8):
    e=pcbnew.PCB_TEXT(b); e.SetText(t); e.SetPosition(V(x,y)); e.SetLayer(pcbnew.F_SilkS); e.SetTextSize(V(sz,sz)); e.SetTextThickness(mm(.12)); b.Add(e)
for d in b.GetDrawings():
    if d.GetClass()=='PCB_TEXT':
        if d.GetText()=='APPROVE': d.SetPosition(V(38.5,41.6))
        if d.GetText()=='SECURE ELEMENT': d.SetPosition(V(62.0,68.0))
st('NEXT',38.3,55.5); st('SCREEN',50.8,69.6); st('(OPTIONAL)',50.8,70.8,.7)
Z_=pcbnew.ZONE_FILLER(b); Z_.Fill(b.Zones())
# --- ground islands: drop stitching vias that only hold up a floating patch of copper
def islands():
    z=[z for z in b.Zones() if z.GetNetname()==G][0]; par={}
    def fd(a):
        par.setdefault(a,a)
        while par[a]!=a: a=par[a]
        return a
    pol={L:z.GetFilledPolysList(L) for L in(F_,B_)}
    its=[t for t in b.GetTracks() if t.GetNetname()==G]+[p for f in b.GetFootprints() for p in f.Pads() if p.GetNetname()==G]; nodes={}
    for it in its:
        for L in(F_,B_):
            if it.IsOnLayer(L):
                sh=it.GetEffectiveShape(L); bb=it.GetBoundingBox()
                for k in range(pol[L].OutlineCount()):
                    o=pol[L].Outline(k)
                    if o.BBox().Intersects(bb) and pcbnew.SHAPE_POLY_SET(o).Collide(sh,0):
                        ps=pcbnew.SHAPE_POLY_SET(); ps.AddOutline(o)
                        for h in range(pol[L].HoleCount(k)): ps.AddHole(pol[L].Hole(k,h))
                        if ps.Collide(sh,0): par[fd(ID(it))]=fd((L,k))
    tk=[t for t in its if t.GetClass()!='PAD']
    for t in tk:
        for q in its:
            if q is not t and t.GetBoundingBox().Intersects(q.GetBoundingBox()):
                for L in(F_,B_):
                    if t.IsOnLayer(L) and q.IsOnLayer(L) and t.GetEffectiveShape(L).Collide(q.GetEffectiveShape(L),0): par[fd(ID(t))]=fd(ID(q))
    r={}
    for it in its: r.setdefault(fd(ID(it)),[]).append(it)
    return sorted(r.values(),key=len,reverse=True)
for _ in range(3):
    I=islands(); n=0
    for grp in I[1:]:
        if not any(x.GetClass()=='PAD' for x in grp):
            for x in grp:
                if x.GetClass()=='PCB_VIA': b.Delete(x); n+=1
    if not n: break
    b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones())
print('END ground pieces',len(I),[[x.GetParentFootprint().GetReference()+'.'+x.GetNumber() for x in q if x.GetClass()=='PAD'] for q in I[1:]])
b.Save(OUT+'/RP2354.kicad_pcb')
