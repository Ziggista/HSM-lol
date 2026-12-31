import pcbnew,sys
sys.path.insert(0,'.'); from attach_models import attach
b=pcbnew.LoadBoard('b.kicad_pcb'); print(attach(b,'J3',False)); K='${KICAD9_3DMODEL_DIR}/'
def add(f,p,off=(0,0,0),rot=(0,0,0)):
    m=pcbnew.FP_3DMODEL(); m.m_Filename=p; m.m_Offset=pcbnew.VECTOR3D(*map(float,off)); m.m_Rotation=pcbnew.VECTOR3D(*map(float,rot)); f.Models().push_back(m)
W=lambda n:'/r/w/m/%s.wrl'%n
for f in b.GetFootprints():
    r=f.GetReference()
    if r[:2]=='SW' and r!='SW1': f.Models().clear(); add(f,W(f'KEY{int(r[2:])-10}'),(-2.54,-5.08,0),(0,0,180))
    if r=='J2': f.Models().clear()
    if r=='D1': f.Models().clear(); add(f,K+'LED_THT.3dshapes/LEDG.step')
    if r=='J5': f.Models().clear(); add(f,K+'Connector_PinSocket_2.54mm.3dshapes/PinSocket_2x06_P2.54mm_Vertical.step',(2.54,0,0))
b.Save('v.kicad_pcb')
for f in b.GetFootprints():
    if f.GetReference()=='H7': add(f,W('SPACER11')); add(f,'/r/w/W72.wrl',(0,0,11.8),(0,0,180))
b.Save('v72.kicad_pcb')
