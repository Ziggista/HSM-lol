"""Layout fixes for JLCPCB's published limits, made on the finished boards. Runs once on each, with KiCad 9's own Python:
  python factory_fixes6.py <board.kicad_pcb> [KiCad's WSON-8-1EP_8x6mm_P1.27mm_EP3.4x4.3mm.kicad_mod]
Main boards need the second path. What it does:
- Under U7 (64 MB flash) and U6 (SE052F), moves the ground holes into the gaps between the paste openings and makes the openings a little smaller.
- Moves single holes that were too close to another hole or to a pin's hole.
- Asks for 0.2 mm between copper and every hole, then refills the copper."""
import sys,re,math,pathlib,pcbnew
mm=pcbnew.FromMM; X=pcbnew.VECTOR2I_MM; path=pathlib.Path(sys.argv[1]); name=path.stem
W='WSON-8-1EP_8x6mm_P1.27mm_EP3.4x4.3mm'
PASTE={'U7':((.9,1.125),(1.27,1.63)),'U6':((.65,.65),(.9,.9))}   # opening centre and size, in the part's own directions
cross=lambda row,col:[(x,0) for x in row]+[(0,y) for y in col]    # offsets on the board, millimetres
HOLES={'HSM6':{'U6':cross((),(-1.1,-.5,.5,1.1)),'U7':cross((-1.9,-1.3,-.65,0,.65,1.3),(-.65,.65,1.3))},
 'HSM6B':{'U6':cross((),(-1.1,-.5,.5,1.1)),'U7':cross((-1.9,-1.3,-.65,0,.6,1.4),(-1.3,-.65,.65,1.3))}}   # copper rings at least 0.15 mm apart
HOLE={'HSM6':(.45,.25),'HSM6B':(.45,.2)}   # copper and drill
MOVE={'HSM6B':(('/W_SCK',(81.5,98.3),(81.49,98.31)),('GND',(116.8,101.6),(116.9,101.65)),('/SCR_P1',(80,62.5),(80.05,62.5)),('GND',(124,78),(124.05,77.92))),
 'HSM5c-keys':(('GND',(58.4,80),(58.5,80)),)}

def set_paste(text,ref):
    (cx,cy),(w,h)=PASTE[ref]
    def one(m):
        s=re.sub(r'\(at (-?)[\d.]+ (-?)[\d.]+\)',lambda a:f'(at {a[1]}{cx:g} {a[2]}{cy:g})',m[0],count=1)
        return re.sub(r'\(size [\d. ]+\)',f'(size {w:g} {h:g})',s,count=1)
    text,n=re.subn(r'\t\(pad "" smd roundrect\n.*?\n\t\)\n',one,text,flags=re.S); assert n==4,n
    return text

pro=path.with_suffix('.kicad_pro'); t=pro.read_bytes(); pro.write_bytes(re.sub(rb'("min_hole_clearance": )[\d.]+',rb'\g<1>0.2',t).replace(b'"min_via_diameter": 0.5,',b'"min_via_diameter": 0.45,' if name=='HSM6' else b'"min_via_diameter": 0.5,'))
b=pcbnew.LoadBoard(str(path)); F={f.GetReference():f for f in b.GetFootprints()}
vias=lambda:[v for v in b.GetTracks() if v.Type()==pcbnew.PCB_VIA_T]
if name in HOLES:
    lib=path.parent/'hsm.pretty'; se=lib/'NXP_SOT917-7_HVQFN20.kicad_mod'
    se.write_text(set_paste(se.read_text(encoding='utf-8'),'U6'),encoding='utf-8',newline='\n')
    (lib/f'{W}.kicad_mod').write_text(set_paste(pathlib.Path(sys.argv[2]).read_text(encoding='utf-8'),'U7'),encoding='utf-8',newline='\n')
    sch=path.with_suffix('.kicad_sch'); s=sch.read_bytes(); old=f'"Package_SON:{W}"'.encode(); assert s.count(old)==1; sch.write_bytes(s.replace(old,f'"hsm:{W}"'.encode()))
    F['U7'].SetFPID(pcbnew.LIB_ID('hsm',W))
    for ref,off in HOLES[name].items():
        f=F[ref]; c=f.GetPosition(); (cx,cy),(w,h)=PASTE[ref]
        paste=[p for p in f.Pads() if p.GetNumber()=='' and p.IsOnLayer(pcbnew.F_Paste)]; assert len(paste)==4
        for p in paste:
            q=p.GetFPRelativePosition(); p.SetFPRelativePosition(X(math.copysign(cx,q.x),math.copysign(cy,q.y))); p.SetSize(X(w,h))
        pad=max(f.Pads(),key=lambda p:p.GetBoundingBox().GetArea()); gnd=pad.GetNet(); assert gnd.GetNetname()=='GND'
        for v in [v for v in vias() if pad.HitTest(v.GetPosition())]: assert v.GetNetname()=='GND'; b.Delete(v)
        for x,y in off:
            v=pcbnew.PCB_VIA(b); v.SetPosition(c+X(x,y)); v.SetWidth(mm(HOLE[name][0])); v.SetDrill(mm(HOLE[name][1])); v.SetNet(gnd); b.Add(v)
            gap=min(math.hypot(max(abs(v.GetPosition().x-p.GetPosition().x)-p.GetBoundingBox().GetWidth()/2,0),max(abs(v.GetPosition().y-p.GetPosition().y)-p.GetBoundingBox().GetHeight()/2,0)) for p in paste)/1e6-HOLE[name][1]/2
            near=[math.hypot(v.GetPosition().x-o.GetPosition().x,v.GetPosition().y-o.GetPosition().y)/1e6 for o in vias() if o.GetPosition()!=v.GetPosition()]; assert min(near)>=HOLE[name][0]+.149,(ref,x,y,min(near))
            assert gap>.07,(ref,x,y,gap)
for net,a,z in MOVE.get(name,()):
    a,z=X(*a),X(*z); v=[v for v in vias() if v.GetPosition()==a]; assert len(v)==1 and v[0].GetNetname()==net,(net,len(v)); v[0].SetPosition(z)
    for k in b.GetTracks():
        if k.Type()==pcbnew.PCB_TRACE_T and k.GetNetname()==net:
            if k.GetStart()==a: k.SetStart(z)
            if k.GetEnd()==a: k.SetEnd(z)
b.GetDesignSettings().m_HoleClearance=mm(.2)
b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); pro_text=pro.read_bytes(); pcbnew.SaveBoard(str(path),b); pro.write_bytes(pro_text)
print(name,'saved')
