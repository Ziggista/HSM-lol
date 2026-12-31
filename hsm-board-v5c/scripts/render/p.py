import pcbnew,sys
sys.path.insert(0,'.'); from attach_models import attach
K='${KICAD9_3DMODEL_DIR}/'; W=lambda n:'/r/w/m/%s.wrl'%n
def add(f,p,off=(0,0,0),rot=(0,0,0)):
    m=pcbnew.FP_3DMODEL(); m.m_Filename=p; m.m_Offset=pcbnew.VECTOR3D(*map(float,off)); m.m_Rotation=pcbnew.VECTOR3D(*map(float,rot)); f.Models().push_back(m)
for out,scr in(('m.kicad_pcb','J3'),('mb.kicad_pcb',None)):
    b=pcbnew.LoadBoard('/m/v5c/HSM5c.kicad_pcb'); print(attach(b,scr,False))
    for f in b.GetFootprints():
        r=f.GetReference()
        if r in('J2','J8','J9','J10','J11','Y3',*(f'R{i}' for i in range(121,129))): f.Models().clear()
        if r=='J7': f.Models().clear(); add(f,'/r/w/vc/SOCK12.wrl')
        if r[0]=='D' and r[1:] in map(str,[1,2,*range(11,22)]): f.Models().clear(); add(f,'/r/w/vc/LED%s.wrl'%('G' if r in('D1','D19','D20','D21') else 'R'))
    b.Save(out)
b=pcbnew.LoadBoard('/m/k5c/HSM5c-keys.kicad_pcb')
for f in b.GetFootprints():
    r=f.GetReference()
    if r[:2]=='SW': f.Models().clear(); add(f,W(f'KEY{int(r[2:])-10}'),(-2.54,-5.08,0),(0,0,0))
    if r=='J1': f.Models().clear(); add(f,'/r/w/vc/PINS12.wrl')
    if r=='H1' and len(sys.argv)>1: add(f,'/r/w/vc/m.wrl',(0,0,-12.6))
b.Save('ka.kicad_pcb' if len(sys.argv)>1 else 'k.kicad_pcb')
