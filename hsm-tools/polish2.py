import pcbnew,json,subprocess
P='/w/v3/RP2354.kicad_pcb'; mm=pcbnew.FromMM; T=pcbnew.ToMM; V=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y))
b=pcbnew.LoadBoard(P)
J=b.FindFootprintByReference('J1')
for g in list(J.GraphicalItems()):
    if g.GetClass()=='PCB_SHAPE' and g.GetLayer()==pcbnew.F_SilkS and max(T(g.GetStart().x),T(g.GetEnd().x))>98: J.Delete(g); print('off-board silk gone')
b.FindFootprintByReference('R54').Reference().SetPosition(V(87.6,40.0))
for d in b.GetDrawings():
    if d.GetClass()=='PCB_TEXT' and d.GetText().startswith('3.3 VIN'): d.SetPosition(V(54.9,54.42))
b.Save(P)
for k in range(12):
    subprocess.run('kicad-cli pcb drc --severity-all --format json -o /tmp/d.json '+P,shell=True,capture_output=True)
    d=json.load(open('/tmp/d.json')); ids=[i['uuid'] for v in d['violations'] if v['type']=='track_dangling' for i in v['items']]
    print('dangling',len(ids),'unconnected',len(d['unconnected_items']))
    if not ids or d['unconnected_items']: break
    b=pcbnew.LoadBoard(P)
    for t in list(b.GetTracks()):
        if t.m_Uuid.AsString() in ids: b.Delete(t)
    pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(P)
