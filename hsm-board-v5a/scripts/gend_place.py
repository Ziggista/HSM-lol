"""Version 5 board, step 1: outline from version 4, four layers, footprints and nets. Runs in the KiCad 9 container."""
import sys; sys.path.insert(0,'tools')
import pcbnew
from k import parse,kids
from daughter import P,W,H,NAME,BACK
mm=pcbnew.FromMM; T=pcbnew.ToMM; X0,Y0=40.0,110.0; XY=lambda x,y:pcbnew.VECTOR2I(mm(round(X0+x,4)),mm(round(Y0-y,4)))
FP='/usr/share/kicad/footprints/'
b=pcbnew.LoadBoard('v4k/RP2354.kicad_pcb'); old={}
for f in b.GetFootprints(): old[f.GetReference()]=f
for t in list(b.GetTracks())+list(b.Zones())+list(b.GetFootprints()): b.Delete(t)
for d in list(b.GetDrawings()):
    b.Delete(d)
RR=2.0
def eg(a,c,m=None):
    q=pcbnew.PCB_SHAPE(b); q.SetLayer(pcbnew.Edge_Cuts); q.SetWidth(mm(.1))
    if m: q.SetShape(pcbnew.SHAPE_T_ARC); q.SetArcGeometry(XY(*a),XY(*m),XY(*c))
    else: q.SetShape(pcbnew.SHAPE_T_SEGMENT); q.SetStart(XY(*a)); q.SetEnd(XY(*c))
    b.Add(q)
k=RR*(1-2**-.5)
eg((RR,0),(W-RR,0)); eg((W-RR,0),(W,RR),(W-k,k)); eg((W,RR),(W,H-RR)); eg((W,H-RR),(W-RR,H),(W-k,H-k)); eg((W-RR,H),(RR,H)); eg((RR,H),(0,H-RR),(k,H-k)); eg((0,H-RR),(0,RR)); eg((0,RR),(RR,0),(k,k))
b.SetCopperLayerCount(2)
n=parse(open(NAME+'/n.net').read()); comp={kids(c,'ref')[0][1]:c for c in kids(kids(n,'components')[0],'comp')}; pn={}
for net in kids(kids(n,'nets')[0],'net'):
    nm=kids(net,'name')[0][1]
    if b.FindNet(nm) is None: b.Add(pcbnew.NETINFO_ITEM(b,nm))
    for q in kids(net,'node'): pn[kids(q,'ref')[0][1],kids(q,'pin')[0][1]]=nm
for r,(sym,val,fp,mpn,lcsc,x,y,rot,nets,bom) in P.items():
    lib,name=fp.split(':'); f=pcbnew.FootprintLoad(NAME+'/hsm.pretty' if lib=='hsm' else FP+lib+'.pretty',name); assert f,fp
    f.SetFPID(pcbnew.LIB_ID(lib,name)); f.SetReference(r); f.SetValue(val); b.Add(f); f.SetPosition(XY(x,y)); f.SetOrientationDegrees(rot)
    f.SetPath(pcbnew.KIID_PATH('/'+kids(comp[r],'tstamps')[0][1]))
    for k,v in(('MPN',mpn),('LCSC',lcsc)):
        if v: f.SetField(k,v); f.GetFieldByName(k).SetVisible(False)
    f.Value().SetVisible(False)
    if not bom: f.SetExcludedFromBOM(True); f.SetExcludedFromPosFiles(True)
    for p in f.Pads():
        if (r,p.GetNumber()) in pn: p.SetNet(b.FindNet(pn[r,p.GetNumber()]))
    if r in BACK:   # connector on the back, centred on its position
        f.Flip(f.GetPosition(),pcbnew.FLIP_DIRECTION_LEFT_RIGHT); q=[p.GetPosition() for p in f.Pads()]; t=XY(x,y); f.Move(pcbnew.VECTOR2I(t.x-sum(p.x for p in q)//len(q),t.y-sum(p.y for p in q)//len(q)))
    R=f.Reference(); R.SetTextSize(pcbnew.VECTOR2I(mm(.7),mm(.7))); R.SetTextThickness(mm(.11)); R.SetTextAngleDegrees(0)
b.Save(''+NAME+'/'+NAME+'.kicad_pcb')
