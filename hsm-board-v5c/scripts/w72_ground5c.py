"""Ground area under the W72, copied from NXP's FRDM-MCXW72 board (UG10273 rev 1.1, page 13, figure 9): 12 holes between 20 paste openings.
Runs in the KiCad 9 container after gen5c_pcb.py: python3 w72_ground5c.py <board> <NXP_SOT619-17_HVQFN48.kicad_mod>
Positions were measured from the figure, using the 0.5 mm pin pitch as the ruler. NXP's design files (91744 rev D) later put every hole within 0.03 mm and every paste opening within 0.06 mm of these. The guide gives the 0.25 mm drill on page 4."""
import sys,math,re,uuid,pcbnew
mm=pcbnew.FromMM; X=lambda x,y:pcbnew.VECTOR2I(mm(x),mm(y))
HX,HY=(-1.35,0,1.35),(-1.665,-.555,.555,1.665)          # holes
PX,PY=(-2.04,-.68,.68,2.04),(-2.2,-1.1,0,1.1,2.2); PW,PH=.95,.63   # paste
if __name__=='__main__':
    path,mod=sys.argv[1:3]
    s=open(mod).read(); s,n=re.subn(r'\t\(pad "" smd rect\n.*?\n\t\)\n','',s,flags=re.S); assert n in(9,20),n
    new=''.join(f'\t(pad "" smd rect\n\t\t(at {x:g} {y:g})\n\t\t(size {PW} {PH})\n\t\t(layers "F.Paste")\n\t\t(thermal_bridge_angle 45)\n\t\t(uuid "{uuid.uuid4()}")\n\t)\n' for x in PX for y in PY)
    i=s.index('\t(pad "49"'); s=s[:i]+new+s[i:]
    s=re.sub(r'\(descr "[^"]*"\)','(descr "NXP HVQFN48 SOT619-17(DD), 7x7 mm, 0.5 mm pitch; pads and mask per NXP drawing 98ASA02055D, centre paste as on NXP\'s FRDM-MCXW72 board")',s,count=1); open(mod,'w').write(s)
    b=pcbnew.LoadBoard(path); u=next(f for f in b.GetFootprints() if f.GetReference()=='U10'); c=u.GetPosition(); cx,cy=pcbnew.ToMM(c.x),pcbnew.ToMM(c.y); assert u.GetOrientationDegrees()==0
    P=[p for p in u.Pads() if p.GetNumber()=='']; assert len(P) in(9,20)
    while len(P)<20: q=pcbnew.PAD(P[0]); u.Add(q); P.append(q)
    for p,(x,y) in zip(P,((x,y) for x in PX for y in PY)): p.SetPosition(X(cx+x,cy+y)); p.SetSize(X(PW,PH))
    u.SetLibDescription(re.search(r'\(descr "([^"]*)"',s)[1])
    old=[t for t in b.GetTracks() if t.Type()==pcbnew.PCB_VIA_T and max(abs(t.GetPosition().x-c.x),abs(t.GetPosition().y-c.y))<mm(2.8)]; assert len(old)==9,len(old); gnd=old[0].GetNet()
    for v in old: b.Delete(v)
    for x in HX:
        for y in HY: v=pcbnew.PCB_VIA(b); v.SetPosition(X(cx+x,cy+y)); v.SetWidth(mm(.5)); v.SetDrill(mm(.25)); v.SetNet(gnd); b.Add(v)
    # the 1.1 V track on the back moves to the gap between two columns of holes
    core=b.FindNet('/W_CORE'); near=lambda p:max(abs(p.x-c.x),abs(p.y-c.y))<mm(2.6); a,z=X(cx-.2,cy+3.4),X(cx+.6,cy-4.1)
    k=[t for t in b.GetTracks() if t.Type()==pcbnew.PCB_TRACE_T and t.GetNetCode()==core.GetNetCode() and t.GetLayer()==pcbnew.B_Cu and (near(t.GetStart()) or near(t.GetEnd()))]; assert len(k)==5,len(k); w=k[0].GetWidth()
    for t in k: b.Delete(t)
    pts=[a,X(cx-.2,cy+2.7),X(cx+.675,cy+1.825),X(cx+.675,cy-4.025),z]
    for p,q in zip(pts,pts[1:]): t=pcbnew.PCB_TRACK(b); t.SetStart(p); t.SetEnd(q); t.SetWidth(w); t.SetLayer(pcbnew.B_Cu); t.SetNet(core); b.Add(t)
    b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(path)
    gap=min(math.hypot(max(abs(hx-px)-PW/2,0),max(abs(hy-py)-PH/2,0)) for hx in HX for hy in HY for px in PX for py in PY)
    print('holes',12,'paste openings',len(P),'paste cover %.0f%%'%(100*20*PW*PH/5.6**2),'hole centre to nearest paste %.2f mm'%gap)
