import pcbnew,os
P='/w/v3/RP2354.kicad_pcb'; b=pcbnew.LoadBoard(P); mm=pcbnew.FromMM; V=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y)); T=pcbnew.ToMM
U=b.FindFootprintByReference('U6'); L=b.FindFootprintByReference('L1')
def rel(p,x,y): p.SetFPRelativePosition(V(x,y))
for p in U.Pads():
    n=p.GetNumber(); q=p.GetFPRelativePosition(); x,y=T(q.x),T(q.y)
    if n=='21':
        p.SetSize(V(2.5,2.5)); p.SetLocalSolderMaskMargin(mm(.05))
    elif n=='':
        rel(p,.6 if x>0 else -.6,.6 if y>0 else -.6); p.SetSize(V(1,1))
    else:
        if abs(x)>abs(y): rel(p,1.95 if x>0 else -1.95,y)
        else: rel(p,x,1.95 if y>0 else -1.95)
        s=p.GetSize(); p.SetSize(V(.9,.27) if s.x>s.y else V(.27,.9)); p.SetRoundRectRadiusRatio(.5); p.SetLocalSolderMaskMargin(mm(.05))
U.SetLibDescription('NXP HVQFN20 SOT917-7, 4x4 mm, 0.5 mm pitch; pads per NXP reflow footprint, 27 March 2024')
L.SetPosition(V(84.7,48.94))
for p in L.Pads():
    rel(p,-1 if p.GetNumber()=='1' else 1,0); p.SetSize(V(1,1.6)); p.SetRoundRectRadiusRatio(.25)
for g in list(L.GraphicalItems()):
    if g.GetClass()!='PCB_SHAPE': continue
    if g.GetLayer()==pcbnew.F_CrtYd: g.SetStart(L.GetPosition()+V(-.95,-1.65)); g.SetEnd(L.GetPosition()+V(.95,1.65))
    elif g.GetLayer()==pcbnew.F_Fab: g.SetStart(L.GetPosition()+V(-.8,-1)); g.SetEnd(L.GetPosition()+V(.8,1))
    elif g.GetLayer()==pcbnew.F_SilkS: L.Delete(g)
L.SetLibDescription('Abracon AOTA-B201610S; pads per Abracon drawing rev A; pad 1 is the dot end (1.1 V)')
def near(p,x,y): return abs(T(p.x)-x)<.002 and abs(T(p.y)-y)<.002
C=None
for t in b.GetTracks():
    if t.GetClass()=='PCB_VIA':
        if near(t.GetPosition(),85.82,47.9): t.SetPosition(V(85.95,47.82)); C=t.GetNet(); print('cc via')
        elif near(t.GetPosition(),83.75,47.160319): t.SetWidth(mm(.5)); print('cc via size')
        elif near(t.GetPosition(),62.05,59.82): t.SetPosition(V(62.05,59.77)); print('v3 via')
    else:
        for g,s in((t.GetStart,t.SetStart),(t.GetEnd,t.SetEnd)):
            if near(g(),85.82,47.9): s(V(86.03,47.9) if t.GetLayer()==pcbnew.F_Cu else V(85.95,47.82)); print('trk')
            if t.GetLayer()==pcbnew.B_Cu and near(g(),67.78,59.3): s(V(67.88,59.2)); print('o22')
            if t.GetLayer()==pcbnew.B_Cu and near(g(),61.5,59.3): s(V(61.6,59.2)); O=t.GetNet(); print('o22')
            if near(g(),62.05,59.82): s(V(62.05,59.77)); print('v3 trk')
            if near(g(),62.5,59.82): s(V(62.5,59.77)); print('v3 trk')
k=pcbnew.PCB_TRACK(b); k.SetStart(V(61.6,59.2)); k.SetEnd(V(61.5,59.3)); k.SetWidth(mm(.2)); k.SetLayer(pcbnew.B_Cu); k.SetNet(O); b.Add(k)
k=pcbnew.PCB_TRACK(b); k.SetStart(V(85.95,47.82)); k.SetEnd(V(86.03,47.9)); k.SetWidth(mm(.155)); k.SetLayer(pcbnew.F_Cu); k.SetNet(C); b.Add(k)
for d in list(b.GetDrawings()):
    if d.GetClass()=='PCB_SHAPE' and d.GetShape()==pcbnew.SHAPE_T_CIRCLE and d.GetLayer()==pcbnew.F_SilkS and abs(T(d.GetCenter().x)-85.5)<.05 and abs(T(d.GetCenter().y)-47.5)<.05: d.SetCenter(V(85.65,47.28)); d.SetEnd(V(85.77,47.28)); print('dot')
lib='/w/v3/hsm.pretty'; os.makedirs(lib,exist_ok=True); import shutil; D=lib+'/R_0402_1005Metric.kicad_mod'; shutil.copy('/usr/share/kicad/footprints/Resistor_SMD.pretty/R_0402_1005Metric.kicad_mod',D)
for f,n in((U,'NXP_SOT917-7_HVQFN20'),(L,'Abracon_AOTA-B201610S')):
    f.SetFPID(pcbnew.LIB_ID('hsm',n)); c=pcbnew.FOOTPRINT(f)
    c.SetOrientationDegrees(0); c.SetPosition(V(0,0)); c.SetReference('REF**')
    for p in c.Pads(): p.SetNetCode(0)
    pcbnew.FootprintSave(lib,c)
os.remove(D)
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(P)
