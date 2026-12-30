"""Turn the version 3 board into version 4 (MCX W72 in place of the TPM position, 4 mm deeper).
Runs inside the KiCad 9 container: python3 tools/gen4_pcb.py  (paths are relative to the work folder)"""
import pcbnew,json,math,re,os
F,B=pcbnew.F_Cu,pcbnew.B_Cu; G='GND'; V3='+3V3'; mm=pcbnew.FromMM; T=pcbnew.ToMM; V=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y))
P='v4/RP2354.kicad_pcb'; b=pcbnew.LoadBoard('v3/kicad/RP2354.kicad_pcb'); paths=json.load(open('v4paths.json')); FP='/usr/share/kicad/footprints/'
DY=4.0   # extra depth
# --- NXP SOT619-17(D) footprint, pads from NXP's drawing 98ASA01307D pages 4 to 6
LIB='v4/hsm.pretty'
if not os.path.exists(LIB+'/NXP_SOT619-17_HVQFN48.kicad_mod'):
    f=pcbnew.FootprintLoad(FP+'Package_DFN_QFN.pretty','QFN-48-1EP_7x7mm_P0.5mm_EP5.6x5.6mm')
    for p in list(f.Pads()):
        n=p.GetNumber(); q=p.GetFPRelativePosition(); x,y=T(q.x),T(q.y)
        if n=='49': p.SetSize(V(5.6,5.6)); p.SetLocalSolderMaskMargin(mm(.05))
        elif n=='': f.Delete(p)
        else:
            side=abs(x)>abs(y); s=3.4625
            p.SetFPRelativePosition(V(math.copysign(s,x),y) if side else V(x,math.copysign(s,y)))
            p.SetSize(V(.875,.27) if side else V(.27,.875)); p.SetShape(pcbnew.PAD_SHAPE_OVAL); p.SetLocalSolderMaskMargin(mm(.05))
    for i in(-1.8,0,1.8):
        for j in(-1.8,0,1.8):
            p=pcbnew.PAD(f); p.SetNumber(''); p.SetAttribute(pcbnew.PAD_ATTRIB_SMD); p.SetShape(pcbnew.PAD_SHAPE_RECT); p.SetSize(V(1.46,1.46)); l=pcbnew.LSET(); l.AddLayer(pcbnew.F_Paste); p.SetLayerSet(l); f.Add(p); p.SetFPRelativePosition(V(i,j))
    f.SetLibDescription('NXP HVQFN48 SOT619-17(D), 7x7 mm, 0.5 mm pitch; pads, mask and paste per NXP drawing 98ASA01307D'); f.SetFPID(pcbnew.LIB_ID('hsm','NXP_SOT619-17_HVQFN48')); pcbnew.FootprintSave(LIB,f)
# --- remove the TPM group with its copper
for r in('U7','R66','R67','R68','R70','R69','C47','C48','C49'): b.Delete(b.FindFootprintByReference(r))
def at(p): return T(p.x),T(p.y)
kill=[]
for t in b.GetTracks():
    (x,y),(u,v)=at(t.GetStart()),at(t.GetEnd()); n=t.GetNetname(); lo=y>=55.69 and v>=55.69 and max(y,v)>56.6
    if n in('/o26','/o27','/o28','/o29','/TPM_I2C_SEL') and lo: kill.append(t)
    if n==V3 and lo and (x>70 or u>70): kill.append(t)
    if t.GetClass()=='PCB_VIA' and n==G and x>69 and 56.4<y<67.6: kill.append(t)
print('removed copper',len(kill)); [b.Delete(t) for t in kill]
for d in list(b.GetDrawings()):
    if d.GetClass()=='PCB_TEXT' and d.GetText() in('TPM 2.0','NOT FITTED'): b.Delete(d)
def net(n):
    r=b.FindNet(n)
    if r is None or r.GetNetCode()==0: b.Add(pcbnew.NETINFO_ITEM(b,n)); r=b.FindNet(n)
    return r
new=[]
def put(lib,name,ref,val,x,y,rot,nets,mpn='',dnp=False,ref_at=None,hide=False,bom=True):
    f=pcbnew.FootprintLoad(LIB if lib=='hsm' else FP+lib+'.pretty',name); f.SetFPID(pcbnew.LIB_ID(lib,name)); f.SetReference(ref); f.SetValue(val); f.SetPosition(V(x,y)); b.Add(f); f.SetOrientationDegrees(rot); f.SetPath(pcbnew.KIID_PATH('/'+paths[ref]))
    if mpn: f.SetField('MPN',mpn); f.GetFieldByName('MPN').SetVisible(False)
    for p in f.Pads():
        if p.GetNumber() in nets: p.SetNet(net(nets[p.GetNumber()]))
        if dnp and p.IsOnLayer(pcbnew.F_Paste): l=p.GetLayerSet(); l.RemoveLayer(pcbnew.F_Paste); p.SetLayerSet(l)
    if dnp: f.SetDNP(True)
    if dnp or not bom: f.SetExcludedFromBOM(True); f.SetExcludedFromPosFiles(True)
    R_=f.Reference(); R_.SetTextSize(V(.7,.7)); R_.SetTextThickness(mm(.11)); R_.SetTextAngleDegrees(0)
    if ref_at: R_.SetPosition(V(*ref_at))
    R_.SetVisible(not hide); return f
K10='0402WGF1002TCE'; K4='0402WGF4701TCE'; C1='CL05B104KA5NNNC'; C10='CL05A105KA5NQNC'; C47='GRM155D80E475ME47J'
R=lambda r,v,x,y,rot,a,c,m,**k:put('Resistor_SMD','R_0402_1005Metric',r,v,x,y,rot,{'1':a,'2':c},m,**k)
C=lambda r,v,x,y,rot,a,m,**k:put('Capacitor_SMD','C_0402_1005Metric',r,v,x,y,rot,{'1':a,'2':G},m,**k)
def tr(n,pts,w=.2,l=F):
    for a,c in zip(pts,pts[1:]):
        t=pcbnew.PCB_TRACK(b); t.SetStart(V(*a)); t.SetEnd(V(*c)); t.SetWidth(mm(w)); t.SetLayer(l); t.SetNet(net(n)); b.Add(t); new.append(t)
def via(n,x,y,d=.5):
    v=pcbnew.PCB_VIA(b); v.SetPosition(V(x,y)); v.SetWidth(mm(d)); v.SetDrill(mm(.3)); v.SetNet(net(n)); b.Add(v); new.append(v)
CO,SY,XT,EX,IO,CK,TA,NM=('/W72_'+x for x in('CORE','SYS','XTAL','EXTAL','SWDIO','SWCLK','TAMPER','NMI'))
cx,cy=82.0,63.9
nets={1:'/o24',46:'/o25',48:'/o26',47:'/o27',10:'/o23',43:'/o28',23:'/o29',8:IO,9:CK,25:TA,24:NM,4:V3,6:V3,15:V3,21:V3,29:V3,34:V3,16:CO,41:CO,22:SY,32:XT,33:EX,19:G,49:G}
put('hsm','NXP_SOT619-17_HVQFN48','U8','MCXW727AMFTBT',cx,cy,0,{str(k):v for k,v in nets.items()},'MCXW727AMFTBT',ref_at=(77.2,60.0))
# link to the RP2354A
tr('/o24',[(73.66,55.7),(73.66,57.21),(77.6,61.15),(78.54,61.15)])
tr('/o26',[(78.74,55.7),(78.74,59.2),(79.25,59.71),(79.25,60.44)])
tr('/o27',[(81.28,55.7),(81.28,57.0),(79.75,58.53),(79.75,60.44)])
tr('/o25',[(76.2,55.7),(76.2,57.4),(76.9,58.1),(79.45,58.1),(80.55,59.2)],l=B); via('/o25',80.55,59.2); tr('/o25',[(80.55,59.2),(80.25,59.5),(80.25,60.44)])
tr('/o28',[(83.82,55.7),(83.82,57.2),(81.75,59.27),(81.75,60.44)])
R('R74','4.7k',84.95,57.1,0,'/o28',G,K4,ref_at=(87.2,57.7)); tr('/o28',[(83.82,57.1),(84.44,57.1)])
tr('/o23',[(71.12,55.7),(71.12,59.62),(77.4,65.9)],l=B); via('/o23',77.4,65.9); tr('/o23',[(77.4,65.9),(77.65,65.65),(78.54,65.65)])
R('R73','4.7k',71.12,58.0,270,'/o23',G,K4,ref_at=(69.6,58.0)); tr('/o23',[(71.12,55.7),(71.12,57.49)])
# supply rail, along the bottom
tr(V3,[(51.2,66.6),(67.98,66.6)],.3); tr(V3,[(67.98,66.6),(69.2,66.6),(73.4,70.8),(89.5,70.8),(89.5,67.75)],.4)
# left side
C('C50','100nF',76.3,62.6,180,V3,C1,ref_at=(74.4,62.6)); C('C51','100nF',76.3,63.7,180,V3,C1,ref_at=(74.4,63.7))
tr(V3,[(78.54,62.65),(77.4,62.65)],.25); tr(V3,[(78.54,63.65),(77.4,63.65)],.25); tr(V3,[(77.4,62.65),(76.78,62.6)],.25); tr(V3,[(77.4,63.65),(76.78,63.7)],.25); tr(V3,[(77.4,62.65),(77.4,63.65)],.3)
via(V3,77.4,63.15); tr(V3,[(77.4,63.15),(78.3,64.05),(78.3,70.8)],.3,B); via(V3,78.3,70.8)
tr(IO,[(78.54,64.65),(74.7,64.65),(73.9,65.45),(73.9,68.3)]); tr(CK,[(78.54,65.15),(76.9,65.15),(76.4,65.65),(76.4,68.3)])
TPp=('TestPoint','TestPoint_THTPad_D1.5mm_Drill0.7mm')
put(*TPp,'TP1','W72 SWDIO',73.9,68.4,0,{'1':IO},hide=True,bom=False); put(*TPp,'TP2','W72 SWCLK',76.4,68.4,0,{'1':CK},hide=True,bom=False)
# bottom side
tr(V3,[(80.25,67.36),(80.25,70.8)],.25); C('C52','4.7uF',79.3,69.5,90,V3,C47,ref_at=(79.0,71.5)); tr(V3,[(79.3,69.98),(80.25,69.98)],.25)
C('C53','4.7uF',81.2,69.1,270,CO,C47,ref_at=(81.1,71.5)); tr(CO,[(80.75,67.36),(80.75,68.17),(81.2,68.62)],.25); via(CO,81.95,68.5); tr(CO,[(81.2,68.62),(81.95,68.5)],.25)
tr(CO,[(81.95,68.5),(81.95,60.1),(82.9,59.15)],.4,B); via(CO,82.9,59.15); tr(CO,[(82.75,60.44),(82.75,59.3),(82.9,59.15),(83.92,59.15)],.25)
C('C54','1uF',84.4,59.15,0,CO,C10,ref_at=(87.2,59.5)); C('C55','100nF',84.4,58.15,0,CO,C1,ref_at=(87.2,58.6)); tr(CO,[(83.92,59.15),(83.92,58.15)],.25)
tr(G,[(82.45,69.42),(81.9,69.58),(81.2,69.58)]); tr(G,[(82.25,67.36),(82.25,66.2)]); tr(V3,[(83.25,67.36),(83.25,70.8)],.25); C('C56','1uF',82.45,69.9,90,V3,C10,ref_at=(83.2,71.5)); tr(V3,[(82.45,70.38),(83.25,70.38)],.25)
C('C57','4.7uF',84.1,69.45,270,SY,C47,ref_at=(85.3,71.5)); tr(SY,[(83.75,67.36),(83.75,68.62),(84.1,68.97)])
# right side
tr('/o29',[(84.25,67.36),(84.25,68.0),(84.6,68.35),(86.05,68.35),(86.9,69.2),(87.39,69.2)]); via('/o29',86.4,68.7); R('R71','10k',87.9,69.2,180,V3,'/o29',K10,ref_at=(87.9,70.1)); tr(V3,[(88.41,69.2),(89.5,69.2)],.25)
tr('/o29',[(86.36,55.7),(86.36,57.0),(90.4,61.04),(90.4,65.1),(86.8,68.7),(86.4,68.7)],l=B)
R('R72','10k',88.0,67.75,180,V3,NM,K10,ref_at=(91.0,67.75)); tr(NM,[(84.75,67.36),(84.75,67.55),(84.95,67.75),(87.49,67.75)]); tr(V3,[(88.51,67.75),(89.5,67.75)],.25)
tr(TA,[(85.46,66.65),(92.65,66.65),(92.9,66.4)]); put(*TPp,'TP3','CASE SWITCH',92.9,66.4,0,{'1':TA},hide=True,bom=False)
C('C58','100nF',87.3,65.2,0,V3,C1,ref_at=(89.7,65.65)); tr(V3,[(85.46,64.65),(86.0,64.65),(86.45,65.1),(86.82,65.2)],.25); via(V3,86.4,65.85); tr(V3,[(86.45,65.1),(86.4,65.85)],.25)
tr(V3,[(85.6,70.8),(85.6,66.65),(86.4,65.85),(86.4,59.9)],.3,B); via(V3,85.6,70.8); via(V3,86.4,59.9)
C('C59','100nF',87.1,60.5,0,V3,C1,ref_at=(89.2,60.5)); tr(V3,[(85.46,62.15),(86.0,62.15),(86.5,61.65),(86.62,60.5)],.25); tr(V3,[(86.4,59.9),(86.62,60.5)],.25)
put('Crystal','Crystal_SMD_3225-4Pin_3.2x2.5mm','Y2','32MHz (not fitted)',88.6,62.9,0,{'1':XT,'3':EX,'2':G,'4':G},dnp=True,ref_at=(92.2,64.0))
tr(XT,[(85.46,63.15),(85.95,63.15),(86.55,63.75),(87.5,63.75)],.15); tr(EX,[(85.46,62.65),(86.1,62.65),(86.35,62.9),(88.4,62.9),(89.25,62.05),(89.7,62.05)],.15)
for a,c in(((81.2,69.58),(81.5,70.18)),((84.1,69.93),(84.8,70.1)),((79.3,69.02),(79.3,68.35)),((87.78,65.2),(88.5,65.2)),((87.58,60.5),(88.2,60.05)),((75.82,62.6),(75.0,62.2)),((75.82,63.7),(75.82,62.6)),((84.88,58.15),(85.6,58.65)),((84.88,59.15),(85.6,58.65))):
    tr(G,[a,c],.25)
    if c!=(75.82,62.6) and not any(n_.GetClass()=='PCB_VIA' and at(n_.GetPosition())==c for n_ in new): via(G,*c)
for x in(80.0,81.1,83.0,84.0):
    for y in(61.9,63.25,64.6,65.9): via(G,x,y)
# single-pin nets named by the schematic
for m in re.finditer(r'\(name "(unconnected-\((U8)-[^"]*?-Pad(\d+)\))"',open('net4.net').read()):
    for p in b.FindFootprintByReference(m[2]).Pads():
        if p.GetNumber()==m[3]: p.SetNet(net(m[1]))
# board outline: bottom edge, corner arcs and side ends move down
for d in b.GetDrawings():
    if d.GetLayerName()=='Edge.Cuts':
        if d.GetShape()==pcbnew.SHAPE_T_ARC:
            if T(d.GetCenter().y)>50: d.Move(V(0,DY))
        else:
            for g,s in((d.GetStart,d.SetStart),(d.GetEnd,d.SetEnd)):
                p=g()
                if T(p.y)>60: s(pcbnew.VECTOR2I(p.x,p.y+mm(DY)))
for r_ in('H2','H4'): f=b.FindFootprintByReference(r_); f.Move(V(0,DY))
for z in b.Zones():
    o=z.Outline()
    if z.GetNetname()==G:
        for i in range(o.TotalVertices()):
            p=o.CVertex(i)
            if T(p.y)>67: o.SetVertex(i,pcbnew.VECTOR2I(p.x,p.y+mm(DY)))
obs=[(t.GetNetname(),t.GetEffectiveShape(),t.GetClass()=='PCB_VIA') for t in b.GetTracks()]
for f in b.GetFootprints():
    for p in f.Pads():
        obs.append((p.GetNetname(),p.GetEffectiveShape(F),True))
        if p.GetDrillSize().x: obs.append(('*',p.GetEffectiveHoleShape(),True))
pts=[at(t.GetPosition()) for t in b.GetTracks() if t.GetClass()=='PCB_VIA' and t.GetNetname()==G]; n=0; y=56.0
while y<71.4:
    x=36.0
    while x<98.4:
        if all(math.hypot(x-a,y-d)>1.7 for a,d in pts):
            c=pcbnew.SHAPE_CIRCLE(V(x,y),mm(.25))
            if not any(s.Collide(c,mm(.22)) for _,s,_ in obs): via(G,x,y); pts.append((x,y)); n+=1
        x+=.2
    y+=.2
print('stitch',n)
def st(t,x,y,sz=.8):
    e=pcbnew.PCB_TEXT(b); e.SetText(t); e.SetPosition(V(x,y)); e.SetLayer(pcbnew.F_SilkS); e.SetTextSize(V(sz,sz)); e.SetTextThickness(mm(.12)); b.Add(e)
st('ML-DSA CHIP',94.8,60.9,.75); st('MCX W72',94.8,62.1,.75); st('DIO',73.9,67.0,.7); st('CLK',76.4,69.9,.7); st('CASE',92.9,65.0,.7)
for d in b.GetDrawings():
    if d.GetClass()=='PCB_TEXT' and 'v3' in d.GetText(): d.SetText(d.GetText().replace('v3','v4')); print(d.GetText())
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(P)
