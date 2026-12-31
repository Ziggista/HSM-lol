import pcbnew
b=pcbnew.LoadBoard('m.kicad_pcb')
for f in b.GetFootprints():
    if f.GetReference()=='J3':
        n=pcbnew.FP_3DMODEL(); m=f.Models()[0]; assert 'Socket' in m.m_Filename
        n.m_Filename=m.m_Filename; n.m_Offset=m.m_Offset; n.m_Rotation=m.m_Rotation; n.m_Scale=m.m_Scale
        f.Models().clear(); f.Models().push_back(n)
b.Save('mn.kicad_pcb')
