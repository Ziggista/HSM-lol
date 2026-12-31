"""Give every part on rev C a real STEP model, for the GLB export that blender_render.py turns into pictures.
Headers and sockets that the board files leave off, and optional parts, are only fitted on the 'all' board."""
import pcbnew,sys
sys.path.insert(0,'.'); from attach_models import attach
K='${KICAD9_3DMODEL_DIR}/'; H='${HSM_PARTS_3D}/'
def add(f,p,off=(0,0,0),rot=(0,0,0)):
    m=pcbnew.FP_3DMODEL(); m.m_Filename=p; m.m_Offset=pcbnew.VECTOR3D(*map(float,off)); m.m_Rotation=pcbnew.VECTOR3D(*map(float,rot)); f.Models().push_back(m)
OPT=('J2','J8','J9','J10','J11','Y3')
for out,scr,full in(('g_main',None,0),('g_screen','J3',0),('g_all',None,1)):
    b=pcbnew.LoadBoard('/m/v5c/HSM5c.kicad_pcb'); attach(b,scr,False)
    for f in b.GetFootprints():
        r=f.GetReference()
        if (r in OPT and not full) or (r[0]=='R' and r[1:].isdigit() and 121<=int(r[1:])<=128): f.Models().clear()
        if r=='J7': f.Models().clear(); add(f,K+'Connector_PinSocket_2.54mm.3dshapes/PinSocket_1x12_P2.54mm_Vertical.step')
        if r=='F1': f.Models().clear(); add(f,K+'Fuse.3dshapes/Fuse_0805_2012Metric.step')
    b.Save(out+'.kicad_pcb')
    if full:
        import os
        for f in b.GetFootprints():
            p=[m.m_Filename.replace('${KICAD9_3DMODEL_DIR}','/r/3d').replace('${HSM_PARTS_3D}','/r/w/vc/hsm-parts.3dshapes') for m in f.Models()]
            if not p: print('no model',f.GetReference(),f.GetFPID().GetLibItemName())
            for q in p:
                if not os.path.exists(q): print('MISSING',f.GetReference(),q)
b=pcbnew.LoadBoard('/m/k5c/HSM5c-keys.kicad_pcb'); attach(b,None,True); t=pcbnew.ToMM(b.GetDesignSettings().GetBoardThickness())
for f in b.GetFootprints():
    r=f.GetReference()
    if r=='J1': f.Models().clear(); add(f,K+'Connector_PinHeader_2.54mm.3dshapes/PinHeader_1x12_P2.54mm_Vertical.step',(0,0,-t),(0,180,0))
    print(r,f.GetFPID().GetLibItemName(),f.GetValue(),[round(pcbnew.ToMM(v),2) for v in f.GetPosition()],len(f.Models()))
b.Save('g_keys.kicad_pcb')
# what sits where, for blender_render.py
import json
o={}
for n in('g_main','g_screen','g_all','g_keys'):
    b=pcbnew.LoadBoard(n+'.kicad_pcb'); o[n]={f.GetReference():dict(models=[m.m_Filename.split('/')[-1] for m in f.Models()],x=pcbnew.ToMM(f.GetPosition().x),y=pcbnew.ToMM(f.GetPosition().y),a=f.GetOrientationDegrees(),v=f.GetValue()) for f in b.GetFootprints()}
json.dump(o,open('models.json','w'))
