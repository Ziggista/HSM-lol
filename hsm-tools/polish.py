import pcbnew
P='/w/v3/RP2354.kicad_pcb'; b=pcbnew.LoadBoard(P); mm=pcbnew.FromMM; T=pcbnew.ToMM; V=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y))
for t in list(b.GetTracks()):
    if t.GetClass()=='PCB_TRACK':
        L=T(t.GetLength()); s,e=t.GetStart(),t.GetEnd()
        for (x,y,l,n) in((56.85,43.16,.099,'+3V3'),(90.13,46.58,.1744,'/USB_DM')):
            if abs(L-l)<.001 and t.GetNetname()==n and any(abs(T(p.x)-x)<.02 and abs(T(p.y)-y)<.02 for p in(s,e)): print('removed',n); b.Delete(t); break
J=b.FindFootprintByReference('J1')
for g in list(J.GraphicalItems()):
    if g.GetClass()=='PCB_SHAPE' and g.GetLayer()==pcbnew.F_SilkS:
        s,e=g.GetStart(),g.GetEnd(); print('J1 silk',[round(T(v),2) for v in(s.x,s.y,e.x,e.y)])
        if max(T(s.x),T(e.x))>97.9:
            if T(s.x)>T(e.x): g.SetStart(pcbnew.VECTOR2I(mm(97.85),s.y))
            else: g.SetEnd(pcbnew.VECTOR2I(mm(97.85),e.y))
r=b.FindFootprintByReference('R54').Reference(); print('R54',T(r.GetPosition().x),T(r.GetPosition().y),T(r.GetTextSize().x)); r.SetPosition(V(87.48,37.55))
for d in b.GetDrawings():
    if d.GetClass()=='PCB_TEXT' and d.GetText().startswith('3.3 VIN'): q=d.GetPosition(); print('hdr',T(q.x),T(q.y),T(d.GetTextSize().x)); 
for g in b.FindFootprintByReference('D2').GraphicalItems():
    if g.GetClass()=='PCB_SHAPE' and g.GetLayer()==pcbnew.F_SilkS: print('D2',[round(T(v),2) for v in(g.GetStart().x,g.GetStart().y,g.GetEnd().x,g.GetEnd().y)])
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(P)
