"""Checks the finished board against JLCPCB's published limits for two layers and against rev C's key board, from the files alone. Run with KiCad 9's Python from the repository's top folder."""
import pcbnew,math,itertools
mm=pcbnew.ToMM; L=lambda p:pcbnew.LoadBoard(p); new=L('hsm-board-v6/soft-keys/kicad/HSM6-soft-keys.kicad_pcb'); old=L('hsm-board-v5c/keys/HSM5c-keys.kicad_pcb'); main=L('hsm-board-v6/kicad/HSM6.kicad_pcb')
def fp(b): return {f.GetReference():f for f in b.GetFootprints()}
A,B,M=fp(new),fp(old),fp(main); net=lambda f:{p.GetNumber():p.GetNetname() for p in f.Pads() if p.GetNumber() not in('MP','')}
assert net(A['J1'])==net(B['J1']) and net(A['J2'])==net(B['J2']); same=lambda s:s.replace('/KBTN_OK','/BTN_OK')
assert {k:same(v) for k,v in net(M['J7']).items()}==net(A['J1']); assert {k:same(v) for k,v in net(M['J12']).items()}==net(A['J2']); ball=fp(L('hsm-board-v6/ball/kicad/HSM6B.kicad_pcb')); assert {k:same(v) for k,v in net(ball['J7']).items()}==net(A['J1']) and {k:same(v) for k,v in net(ball['J12']).items()}==net(A['J2'])
print('J1 and J2 match rev C, the 100-leg board and the ball board, pin for pin')
sw=lambda F:{f.GetValue():net(f) for r,f in F.items() if r[:2]=='SW'}; assert sw(A)==sw(B),'keys'; print(len(sw(A)),'keys join the same two wires as on rev C')
ref=lambda F,r,o:(round(mm(F[r].GetPosition().x-F[o].GetPosition().x),3),round(mm(F[r].GetPosition().y-F[o].GetPosition().y),3))
for r in('H2','J1','J2'): assert ref(A,r,'H1')==ref(B,r,'H1'),r
pads=lambda F,r:{p.GetNumber()+str(i):(round(mm(p.GetPosition().x-F['H1'].GetPosition().x),3),round(mm(p.GetPosition().y-F['H1'].GetPosition().y),3)) for i,p in enumerate(F[r].Pads())}
for r in('J1','J2'): assert pads(A,r)==pads(B,r),r
assert pads(A,'J1')==pads(ball,'J7') and ref(A,'H2','H1')==ref(ball,'H2','H1'); print('the ball board\'s J7 and two screw holes line up. Screw holes:',sum(r[0]=='H' for r in A))
print('screw holes, pin row and cable connector sit in the same places relative to each other')
T=[t for t in new.GetTracks() if t.Type()==pcbnew.PCB_TRACE_T]; V=[t for t in new.GetTracks() if t.Type()==pcbnew.PCB_VIA_T]
holes=[(v.GetPosition(),mm(v.GetDrillValue()),v.GetNetname()) for v in V]+[(p.GetPosition(),mm(p.GetDrillSize().x),p.GetNetname()) for f in A.values() for p in f.Pads() if p.GetDrillSize().x]
gap=min(math.dist((mm(a.x),mm(a.y)),(mm(b.x),mm(b.y)))-(d+e)/2 for (a,d,_),(b,e,_) in itertools.combinations(holes,2))
ring=min((mm(v.GetWidth(pcbnew.F_Cu))-mm(v.GetDrillValue()))/2 for v in V); q=new.GetBoardEdgesBoundingBox(); edge=min(min(mm(p.x)-mm(q.GetLeft()),mm(q.GetRight())-mm(p.x),mm(p.y)-mm(q.GetTop()),mm(q.GetBottom())-mm(p.y))-mm(t.GetWidth() if t in T else t.GetWidth(pcbnew.F_Cu))/2 for t in T+V for p in(t.GetStart(),t.GetEnd()))
text=min(mm(d.GetTextSize().y) for d in new.GetDrawings() if d.GetClass()=='PCB_TEXT'); w=min(mm(t.GetWidth()) for t in T)
for n,v,lim in(('narrowest track',w,.1),('smallest hole',min(h[1] for h in holes),.3),('copper ring',ring,.13),('between hole edges',gap,.25),('track to board edge',edge,.2),('printed text height',text,1.0)): print(f'{n}: {v:.3f} mm, limit {lim}',"ok" if v>=lim-1e-6 else "FAIL")
s=new.GetDesignSettings(); print('KiCad was told: copper gap',mm(s.m_MinClearance),', hole to copper',mm(s.m_HoleClearance)); print('size',round(mm(q.GetWidth())-.1,2),'x',round(mm(q.GetHeight())-.1,2))
