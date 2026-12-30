import pcbnew,json,math
b=pcbnew.LoadBoard('/w/hsm/RP2354.kicad_pcb'); P='/w/v3/RP2354.kicad_pcb'; mm=pcbnew.FromMM; T=pcbnew.ToMM; V=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y))
paths=json.load(open('/w/paths3.json')); FP='/usr/share/kicad/footprints/'; F,B=pcbnew.F_Cu,pcbnew.B_Cu; G='GND'; V3='+3V3'; SV='/SE_VDD'
def net(n):
    r=b.FindNet(n)
    if r is None or r.GetNetCode()==0: b.Add(pcbnew.NETINFO_ITEM(b,n)); r=b.FindNet(n)
    return r
new=[]
def put(lib,name,ref,val,x,y,rot,nets,mpn='',dnp=False,ref_at=None):
    f=pcbnew.FootprintLoad(FP+lib+'.pretty',name); f.SetFPID(pcbnew.LIB_ID(lib,name)); f.SetReference(ref); f.SetValue(val); f.SetPosition(V(x,y)); b.Add(f); f.SetOrientationDegrees(rot)
    f.SetPath(pcbnew.KIID_PATH('/'+paths[ref]))
    if mpn: f.SetField('MPN',mpn); f.GetFieldByName('MPN').SetVisible(False)
    for p in f.Pads():
        if p.GetNumber() in nets: p.SetNet(net(nets[p.GetNumber()]))
        if dnp:
            l=p.GetLayerSet(); l.RemoveLayer(pcbnew.F_Paste); p.SetLayerSet(l)
    if dnp: f.SetDNP(True); f.SetExcludedFromBOM(True); f.SetExcludedFromPosFiles(True)
    f.Reference().SetTextSize(V(.7,.7)); f.Reference().SetTextThickness(mm(.11)); f.Reference().SetTextAngleDegrees(0)
    if ref_at: f.Reference().SetPosition(V(*ref_at))
R=lambda r,v,x,y,rot,a,c,m,**k:put('Resistor_SMD','R_0402_1005Metric',r,v,x,y,rot,{'1':a,'2':c},m,**k)
C=lambda r,v,x,y,rot,a,c,m,**k:put('Capacitor_SMD','C_0402_1005Metric',r,v,x,y,rot,{'1':a,'2':c},m,**k)
def tr(n,pts,w=.2,l=F):
    for a,c in zip(pts,pts[1:]):
        t=pcbnew.PCB_TRACK(b); t.SetStart(V(*a)); t.SetEnd(V(*c)); t.SetWidth(mm(w)); t.SetLayer(l); t.SetNet(net(n)); b.Add(t); new.append(t)
def via(n,x,y,d=.5):
    v=pcbnew.PCB_VIA(b); v.SetPosition(V(x,y)); v.SetWidth(mm(d)); v.SetDrill(mm(.3)); v.SetNet(net(n)); b.Add(v); new.append(v)
K4='0402WGF4701TCE'; K10='0402WGF1002TCE'; N22='0402B223K500NT'
# secure element
put('Package_DFN_QFN','TQFN-20-1EP_4x4mm_P0.5mm_EP2.1x2.1mm','U6','SE052F2HN2/Z019HJ',62,62.6,90,{'10':'/o21','11':'/o20','12':V3,'14':'/o22','15':SV,'18':SV,'19':G,'21':G},'SE052F2HN2/Z019HJ',ref_at=(65.3,63.6))
C('C45','22nF',62.5,58.88,90,V3,G,N22,ref_at=(62.6,57.7)); C('C46','22nF',57.92,61.2,180,SV,G,N22,ref_at=(57.9,62.2))
R('R65','10k',59.9,58.7,0,SV,'/o22',K10,ref_at=(59.9,57.7)); R('R63','4.7k',64.7,58.3,180,V3,'/o20',K4,ref_at=(65.6,57.3)); R('R64','4.7k',67.5,60.9,180,V3,'/o21',K4,ref_at=(69.6,60.9))
tr('/o20',[(63.5,55.7),(63.5,60.0),(63,60.5),(63,60.74)]); tr('/o20',[(63.5,58.3),(64.22,58.3)])
tr('/o21',[(66.04,55.7),(66.04,61.0),(65.44,61.6),(63.86,61.6)]); tr('/o21',[(66.04,60.9),(67.02,60.9)])
tr('/o22',[(68.58,55.7),(68.58,58.5),(67.78,59.3),(61.5,59.3)],l=B); via('/o22',61.5,59.3); tr('/o22',[(61.5,60.74),(61.5,59.3),(60.9,58.7),(60.38,58.7)])
tr(SV,[(61,60.74),(61,60.2),(60.6,59.8),(59.4,59.8),(58.9,60.3),(58.9,62.1),(59.4,62.6),(60.14,62.6)]); tr(SV,[(59.42,58.7),(59.42,59.78)]); tr(SV,[(58.9,61.2),(58.4,61.2)])
tr(V3,[(62.5,59.36),(62.5,60.74)]); via(V3,62.05,59.82); tr(V3,[(62.05,59.82),(62.5,59.82)]); tr(V3,[(62.05,59.82),(62.05,65.6)],.3,B); via(V3,62.05,65.6); tr(V3,[(62.05,65.6),(62.05,66.6)],.3)
via(V3,65.1,60.05); tr(V3,[(65.1,60.05),(62.05,60.05)],.25,B); tr(V3,[(65.18,58.3),(65.18,60.0)]); tr(V3,[(67.98,60.9),(67.98,66.6)],.3)
via(G,61.3,62.2); via(G,61.3,63.2); via(G,62.75,62.6)
# unfitted post-quantum chip
D=dict(dnp=True)
q={**{k:V3 for k in('1','8','14','22')},**{k:G for k in('2','9','16','23','32','33')},'17':'/o28','18':'/o29','29':'/o26','30':'/o27','6':'/TPM_I2C_SEL'}
put('Package_DFN_QFN','HVQFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm','U7','TPM 2.0 (not fitted)',82.5,62,0,q,ref_at=(86.3,65.3),**D)
tr('/o27',[(81.28,55.7),(81.28,58.3),(81.75,58.77),(81.75,59.56)]); tr('/o26',[(78.74,55.7),(78.74,57.2),(79.24,57.7),(82.25,57.7)],l=B); via('/o26',82.25,57.7); tr('/o26',[(82.25,57.7),(82.25,59.56)])
tr('/o29',[(86.36,55.7),(86.36,62.85),(85.96,63.25),(84.94,63.25)]); tr('/o28',[(83.82,55.7),(83.82,57.0),(87.2,60.38),(87.2,63.75)],l=B); via('/o28',87.2,63.75); tr('/o28',[(84.94,63.75),(87.92,63.75)])
R('R66','4.7k',78.74,59.08,90,V3,'/o26','',ref_at=(77.2,59.1),**D); R('R67','4.7k',80.18,58.0,0,V3,'/o27','',ref_at=(83.9,57.8),**D); R('R68','10k',88.4,63.75,180,V3,'/o28','',ref_at=(90.6,63.75),**D); R('R70','10k',87.51,61.6,180,V3,'/o29','',ref_at=(87.6,60.7),**D); tr('/o29',[(86.36,61.6),(87.0,61.6)]); tr(V3,[(88.02,61.6),(88.88,61.6),(88.88,63.75)])
S_='/TPM_I2C_SEL'; R('R69','2.2k',76.4,64.8,0,S_,G,'',ref_at=(76.4,65.7),**D); tr(S_,[(80.06,62.75),(79.35,62.75)]); via(S_,79.35,62.75); tr(S_,[(79.35,62.75),(77.3,64.8),(75.1,64.8)],l=B); via(S_,75.1,64.8); tr(S_,[(75.1,64.8),(75.89,64.8)])
C('C47','1uF',77.5,61.2,180,V3,G,'',ref_at=(75.6,61.2),**D); C('C48','100nF',77.5,63.2,180,V3,G,'',ref_at=(75.6,63.2),**D); C('C49','100nF',82.77,65.7,180,V3,G,'',ref_at=(80.6,65.7),**D)
tr('/o26',[(78.74,55.7),(78.74,58.6)]); tr('/o27',[(81.28,58.0),(80.66,58.0)])
tr(V3,[(79.7,58.0),(79.7,58.9),(79.1,59.56),(78.74,59.56),(78.74,66.6)],.3); tr(V3,[(78.74,60.25),(80.06,60.25)]); tr(V3,[(78.74,63.75),(80.06,63.75)]); tr(V3,[(77.98,61.2),(78.74,61.2)]); tr(V3,[(77.98,63.2),(78.74,63.2)])
tr(V3,[(83.25,64.44),(83.25,66.6)]); tr(V3,[(84.94,61.25),(85.8,61.25)]); via(V3,85.8,61.25); tr(V3,[(85.8,61.25),(85.8,65.6)],.3,B); via(V3,85.8,65.6); tr(V3,[(85.8,65.6),(85.8,66.6)],.3); tr(V3,[(88.88,63.75),(88.88,66.6)],.3)
for x,y in((81.6,61.1),(83.4,61.1),(81.6,62.9),(83.4,62.9)): via(G,x,y)
# 3.3 V supply from header pin 1
tr(V3,[(55.88,55.7),(55.08,54.9),(54.2,54.9)],.3); via(V3,54.2,54.9); tr(V3,[(54.2,54.9),(50.4,54.9)],.3,B); via(V3,50.4,54.9); tr(V3,[(50.4,54.9),(50.4,65.8),(51.2,66.6),(88.88,66.6)],.3)
import re
for m in re.finditer(r'\(name "(unconnected-\((U[67])-[^"]*?-Pad(\d+)\))"',open('/w/v3/net.net').read()):
    for p in b.FindFootprintByReference(m[2]).Pads():
        if p.GetNumber()==m[3]: p.SetNet(net(m[1]))
# outline with a notch, so the USB socket stands 0.7 mm proud
for d in list(b.GetDrawings()):
    if d.GetLayerName()=='Edge.Cuts': b.Delete(d)
x0,x1,y0,y1,xn,ya,yb,r=35.2,99.0,34.0,68.0,98.15,38.53,53.13,1.0
def sh(k):
    s=pcbnew.PCB_SHAPE(b,k); s.SetLayer(pcbnew.Edge_Cuts); s.SetWidth(mm(.05)); return s
def seg(*p):
    for a,c in zip(p,p[1:]): s=sh(pcbnew.SHAPE_T_SEGMENT); s.SetStart(V(*a)); s.SetEnd(V(*c)); b.Add(s)
def arc(c,st): s=sh(pcbnew.SHAPE_T_ARC); s.SetCenter(V(*c)); s.SetStart(V(*st)); s.SetArcAngleAndEnd(pcbnew.EDA_ANGLE(90,pcbnew.DEGREES_T)); b.Add(s)
seg((x0+r,y0),(x1-r,y0)); seg((x1,y0+r),(x1,ya),(xn,ya),(xn,yb),(x1,yb),(x1,y1-r)); seg((x1-r,y1),(x0+r,y1)); seg((x0,y1-r),(x0,y0+r))
arc((x0+r,y0+r),(x0,y0+r)); arc((x1-r,y0+r),(x1-r,y0)); arc((x1-r,y1-r),(x1,y1-r)); arc((x0+r,y1-r),(x0+r,y1))
for r_,x in(('H2',37.5),('H4',96.7)): b.FindFootprintByReference(r_).SetPosition(V(x,65.7))
for z in b.Zones():
    if z.GetNetname()==G:
        o=z.Outline(); o.RemoveAllContours(); o.NewOutline()
        for p in((x0-.5,y0-.5),(x1+.5,y0-.5),(x1+.5,y1+.5),(x0-.5,y1+.5)): o.Append(V(*p))
# schematic order changed net names in place; drop ground stitching that new copper hits, then restitch
kill=[]
for t in b.GetTracks():
    if t.GetClass()=='PCB_VIA' and t.GetNetname()==G and not any(t.m_Uuid==n.m_Uuid for n in new):
        s=t.GetEffectiveShape()
        if any(n.GetNetname()!=G and s.Collide(n.GetEffectiveShape(),mm(.2)) for n in new) or T(t.GetPosition().x)>97.75 and 38<T(t.GetPosition().y)<53.6: kill.append(t)
print('old ground vias removed',len(kill),[(round(T(t.GetPosition().x),1),round(T(t.GetPosition().y),1)) for t in kill]); [b.Delete(t) for t in kill]
obs=[t.GetEffectiveShape() for t in b.GetTracks()]
for f in b.GetFootprints():
    for p in f.Pads():
        obs.append(p.GetEffectiveShape(F))
        if p.GetDrillSize().x: obs.append(p.GetEffectiveHoleShape())
pts=[(T(t.GetPosition().x),T(t.GetPosition().y)) for t in b.GetTracks() if t.GetClass()=='PCB_VIA' and t.GetNetname()==G]; n=0; y=56.8
while y<67.4:
    x=36.0
    while x<98.4:
        if all(math.hypot(x-a,y-d)>1.9 for a,d in pts):
            c=pcbnew.SHAPE_CIRCLE(V(x,y),mm(.25))
            if not any(s.Collide(c,mm(.2)) for s in obs): via(G,x,y); pts.append((x,y)); n+=1
        x+=.2
    y+=.2
print('stitch',n)
def st(t,x,y,sz=.8):
    e=pcbnew.PCB_TEXT(b); e.SetText(t); e.SetPosition(V(x,y)); e.SetLayer(pcbnew.F_SilkS); e.SetTextSize(V(sz,sz)); e.SetTextThickness(mm(.12)); b.Add(e)
st('SECURE ELEMENT',52.5-3,63.6); st('TPM 2.0',93.2,60.0); st('NOT FITTED',93.2,61.3)
for d in b.GetDrawings():
    if d.GetClass()=='PCB_TEXT' and 'HSM' in d.GetText(): d.SetText('PQC HSM lab board v3\nfrom jenschr v1.1')
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(P)
