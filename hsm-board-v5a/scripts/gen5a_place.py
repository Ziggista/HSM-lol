"""Version 5 board, step 1: outline from version 4, four layers, footprints and nets. Runs in the KiCad 9 container."""
import sys; sys.path.insert(0,'tools')
import pcbnew
from k import parse,kids
from design5a import P,W,H
mm=pcbnew.FromMM; T=pcbnew.ToMM; X0,Y0=40.0,110.0; XY=lambda x,y:pcbnew.VECTOR2I(mm(round(X0+x,4)),mm(round(Y0-y,4)))
FP='/usr/share/kicad/footprints/'
b=pcbnew.LoadBoard('v4k/RP2354.kicad_pcb'); old={}
for f in b.GetFootprints(): old[f.GetReference()]=f
sw=pcbnew.Cast_to_FOOTPRINT(old['SW3'].Duplicate()) if hasattr(pcbnew,'Cast_to_FOOTPRINT') else old['SW3'].Duplicate()
sw.SetPosition(pcbnew.VECTOR2I(0,0)); sw.SetOrientationDegrees(0)
for p in sw.Pads(): p.SetNetCode(0)
sw.SetFPID(pcbnew.LIB_ID('hsm','SW_Push_1P1T_NO_CK_KMR2')); sw.SetReference('REF**'); sw.SetPath(pcbnew.KIID_PATH('')); pcbnew.FootprintSave('v5/hsm.pretty',sw)
for t in list(b.GetTracks())+list(b.Zones())+list(b.GetFootprints()): b.Delete(t)
for d in list(b.GetDrawings()):
    b.Delete(d)
RR=3.0
def eg(a,c,m=None):
    q=pcbnew.PCB_SHAPE(b); q.SetLayer(pcbnew.Edge_Cuts); q.SetWidth(mm(.1))
    if m: q.SetShape(pcbnew.SHAPE_T_ARC); q.SetArcGeometry(XY(*a),XY(*m),XY(*c))
    else: q.SetShape(pcbnew.SHAPE_T_SEGMENT); q.SetStart(XY(*a)); q.SetEnd(XY(*c))
    b.Add(q)
k=RR*(1-2**-.5)
eg((RR,0),(W-RR,0)); eg((W-RR,0),(W,RR),(W-k,k)); eg((W,RR),(W,H-RR)); eg((W,H-RR),(W-RR,H),(W-k,H-k)); eg((W-RR,H),(RR,H)); eg((RR,H),(0,H-RR),(k,H-k)); eg((0,H-RR),(0,RR)); eg((0,RR),(RR,0),(k,k))
b.SetCopperLayerCount(4); b.SetLayerName(pcbnew.In1_Cu,'In1.Cu'); b.SetLayerName(pcbnew.In2_Cu,'In2.Cu')
n=parse(open('v5/n.net').read()); comp={kids(c,'ref')[0][1]:c for c in kids(kids(n,'components')[0],'comp')}; pn={}
for net in kids(kids(n,'nets')[0],'net'):
    nm=kids(net,'name')[0][1]
    if b.FindNet(nm) is None: b.Add(pcbnew.NETINFO_ITEM(b,nm))
    for q in kids(net,'node'): pn[kids(q,'ref')[0][1],kids(q,'pin')[0][1]]=nm
for r,(sym,val,fp,mpn,lcsc,x,y,rot,nets,bom) in P.items():
    lib,name=fp.split(':'); f=pcbnew.FootprintLoad('v5/hsm.pretty' if lib=='hsm' else FP+lib+'.pretty',name); assert f,fp
    f.SetFPID(pcbnew.LIB_ID(lib,name)); f.SetReference(r); f.SetValue(val); b.Add(f); f.SetPosition(XY(x,y)); f.SetOrientationDegrees(rot)
    f.SetPath(pcbnew.KIID_PATH('/'+kids(comp[r],'tstamps')[0][1]))
    for k,v in(('MPN',mpn),('LCSC',lcsc)):
        if v: f.SetField(k,v); f.GetFieldByName(k).SetVisible(False)
    f.Value().SetVisible(False)
    if not bom: f.SetExcludedFromBOM(True); f.SetExcludedFromPosFiles(True)
    for p in f.Pads():
        if (r,p.GetNumber()) in pn: p.SetNet(b.FindNet(pn[r,p.GetNumber()]))
    R=f.Reference(); R.SetTextSize(pcbnew.VECTOR2I(mm(.7),mm(.7))); R.SetTextThickness(mm(.11)); R.SetTextAngleDegrees(0)
b.Save('v5/HSM5a.kicad_pcb')
