"""Give every part on the ball board a STEP model, for the GLB export that blender6b.py turns into pictures. Runs with KiCad 9's Python, in the work folder.
Usage: python3 boards6b.py [HSM6B.kicad_pcb]"""
import pcbnew,sys,json
sys.path.insert(0,'.'); from attach_models import attach
K='${KICAD9_3DMODEL_DIR}/'
def add(f,p): m=pcbnew.FP_3DMODEL(); m.m_Filename=p; f.Models().push_back(m)
OPT=('J7','Y3'); OWN=('U1','U13')     # J7 stays as empty holes and Y3 is left off; KiCad has no model of these two chips, so blender6b.py draws them
o={}
for out,scr in(('g_main',None),('g_screen','J3')):
    b=pcbnew.LoadBoard(sys.argv[1] if len(sys.argv)>1 else '/m/HSM6B.kicad_pcb'); attach(b,scr,False)
    for f in b.GetFootprints():
        r=f.GetReference()
        if r in OPT+OWN or (r[0]=='R' and r[1:].isdigit() and 121<=int(r[1:])<=128): f.Models().clear()
        if r=='F1': f.Models().clear(); add(f,K+'Fuse.3dshapes/Fuse_0805_2012Metric.step')
    b.Save(out+'.kicad_pcb')
    o[out]={f.GetReference():dict(models=[m.m_Filename.split('/')[-1] for m in f.Models()],x=pcbnew.ToMM(f.GetPosition().x),y=pcbnew.ToMM(f.GetPosition().y),a=f.GetOrientationDegrees(),v=f.GetValue()) for f in b.GetFootprints()}
json.dump(o,open('models.json','w'))
