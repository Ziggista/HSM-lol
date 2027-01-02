"""Joins the 100-leg board and the key board with a small flat cable: one connector on the top of each, J12 and J2.
Ran once, on 2 January 2027, after factory_fixes6.py, from the repository's top folder with KiCad 9's own Python:
  python hsm-board-v6/scripts/add_cable6.py <KiCad's Connector_FFC-FPC.pretty>
The cable leaves the key board's top edge, bends under it and comes back to the main board, so its contacts must be on OPPOSITE sides.
The old 1x12 hole rows stay, wired to the same signals, so a key board still works with boards that have no cable connector.
The main board grows by 8 mm at the bottom, under the key board."""
import sys,re,uuid,pcbnew
mm,MM=pcbnew.ToMM,pcbnew.FromMM; V=lambda x,y:pcbnew.VECTOR2I(MM(x),MM(y))
FP='Hirose_FH12-12S-0.5SH_1x12-1MP_P0.50mm_Horizontal'; MPN='FH12-12S-0.5SH(55)'
def schematic(path,old,new,dx,dy,value,mpn):
    """Copies the pin row's symbol and labels. Both connectors sit turned half round, so pin 1 of the cable is pin 12 of the row."""
    s=open(path,encoding='utf-8',newline='').read(); nl='\r\n' if '\r\n' in s else '\n'; s=s.replace('\r\n','\n')
    def block(i): a=s.rindex('\n\t(symbol\n',0,i); return s[a:s.index('\n\t)',a)+3]
    b=block(s.index(f'(property "Reference" "{old}"')); x,y=map(float,re.search(r'\n\t\t\(at ([\d.]+) ([\d.]+)',b).groups()); yy=[round(y-12.7+2.54*i,2) for i in range(12)]
    L=[]   # the labels on pins 1 to 11; pin 12 is ground
    for m in re.finditer(r'\n\t\(label "([^"]+)"\n\t\t\(at ([\d.]+) ([\d.]+) 180\)[\s\S]*?\n\t\)',s):
        if abs(float(m[2])-(x-5.08))<.01 and float(m[3]) in yy: L.append((yy.index(float(m[3])),m[0],m[1]))
    assert sorted(l[0] for l in L)==list(range(11)),L
    num=lambda v:f'{v:.2f}'.rstrip('0').rstrip('.')
    def shift(t,ddy=None): return re.sub(r'\((at|xy) ([\d.]+) ([\d.]+)',lambda m:f'({m[1]} {num(float(m[2])+dx)} {num(float(m[3])+(dy if ddy is None else ddy))}',t)
    fresh=lambda t:re.sub(r'\(uuid "[^"]+"\)',lambda m:f'(uuid "{uuid.uuid4()}")',t)
    n=fresh(shift(b)); n=n.replace(f'"Reference" "{old}"',f'"Reference" "{new}"').replace(f'(reference "{old}")',f'(reference "{new}")').replace('(in_bom no)','(in_bom yes)')
    n=re.sub(r'("Value" )"[^"]*"',rf'\1"{value}"',n); n=re.sub(r'("Footprint" )"[^"]*"',rf'\1"Connector_FFC-FPC:{FP}"',n)
    if mpn: d=re.search(r'\n\t\t\(property "Description"[\s\S]*?\n\t\t\)',n)[0]; n=n.replace(d,d+d.replace('"Description" ""',f'"MPN" "{MPN}"'))
    out=n
    for i,t,_ in L: out+=fresh(shift(t,dy+2.54*(11-2*i)))
    w=re.search(rf'\n\t\(wire\n\t\t\(pts\n\t\t\t\(xy {num(x-5.08)} {num(yy[11])}\)[\s\S]*?\n\t\)',s)[0]
    g=next(m[0] for m in re.finditer(r'\n\t\(symbol\n\t\t\(lib_id "power:GND"\)[\s\S]*?\n\t\)',s) if f'(at {num(x-7.62)} {num(yy[11])} 0)' in m[0])
    k=max(int(q) for q in re.findall(r'"#PWR0*(\d+)"',s))+1; r=re.search(r'"(#PWR\d+)"',g)
    gg=fresh(shift(g,dy-2.54*11)); gg=gg.replace(r[1],f'#PWR{k:0{len(r[1])-4}d}') if r else gg
    out+=fresh(shift(w,dy-2.54*11))+gg
    i=s.index('\n\t(sheet_instances'); s=s[:i]+out+s[i:]; open(path,'w',encoding='utf-8',newline='').write(s.replace('\n',nl))
    return re.search(r'\n\t\t\(uuid "([^"]+)"',n)[1]
def line(b,net,layer,pts,w=.15):
    for p,q in zip(pts,pts[1:]):
        if p==q: continue
        t=pcbnew.PCB_TRACK(b); t.SetStart(V(*p)); t.SetEnd(V(*q)); t.SetWidth(MM(w)); t.SetLayer(layer); t.SetNet(net); b.Add(t)
def via(b,net,x,y,d,h): v=pcbnew.PCB_VIA(b); v.SetPosition(V(x,y)); v.SetWidth(MM(d)); v.SetDrill(MM(h)); v.SetNet(net); b.Add(v)
def text(b,s,x,y,h,w): t=pcbnew.PCB_TEXT(b); t.SetText(s); t.SetPosition(V(x,y)); t.SetLayer(pcbnew.F_SilkS); t.SetTextSize(pcbnew.VECTOR2I(MM(h),MM(h))); t.SetTextThickness(MM(w)); b.Add(t)
def board(path,lib,old,new,cx,y0,uid,value,mpn,viay,pady,vd,gone):
    """viay: where the signals change side. pady: where the pads are met from."""
    b=pcbnew.LoadBoard(path); F={f.GetReference():f for f in b.GetFootprints()}; H=sorted((p for p in F[old].Pads()),key=lambda p:int(p.GetNumber()))
    f=pcbnew.FootprintLoad(lib,FP); f.SetFPID(pcbnew.LIB_ID('Connector_FFC-FPC',FP)); f.SetReference(new); f.SetValue(value); f.SetPath(pcbnew.KIID_PATH('/'+uid)); b.Add(f)
    f.SetPosition(V(cx,y0)); f.SetOrientationDegrees(180); f.Reference().SetVisible(False)
    if mpn: f.SetField('MPN',MPN); f.GetFieldByName('MPN').SetVisible(False); f.GetFieldByName('MPN').SetLayer(pcbnew.F_Fab)
    for p in f.Pads():
        if p.GetNumber()!='MP': p.SetNet(H[12-int(p.GetNumber())].GetNet())
    for t in list(b.GetTracks()):
        if t.Type()==pcbnew.PCB_VIA_T and any(abs(mm(t.GetPosition().x)-x)<.02 and abs(mm(t.GetPosition().y)-y)<.02 for x,y in gone): assert t.GetNetname()=='GND'; b.Delete(t)
    hy=mm(H[0].GetPosition().y); lev={0:hy+1.4,1:hy+1.1,2:None,**{k:hy+1.1+.3*(k-3) for k in range(3,11)}}
    for k in range(12):
        net=H[k].GetNet(); hx=mm(H[k].GetPosition().x); vx=cx-4.4+.8*k; px=cx-2.75+.5*k; d=abs(vx-px); up=1 if pady>viay else -1
        if k<11:
            y=lev[k]; line(b,net,pcbnew.B_Cu,[(hx,hy),(hx,y),(vx,y),(vx,viay)] if y else [(hx,hy),(hx,hy+2),(vx,hy+2+abs(hx-vx)),(vx,viay)])
        via(b,net,vx,viay,vd,.3); line(b,net,pcbnew.F_Cu,[(vx,viay),(px,viay+up*d),(px,pady)] if up>0 else [(vx,viay),(vx,pady+d+.1),(px,pady+.1),(px,pady)])
    return b
def fill(path,b):
    for z in b.Zones(): z.UnFill()
    pcbnew.SaveBoard(path,b); b=pcbnew.LoadBoard(path); b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); pcbnew.SaveBoard(path,b)
if __name__=='__main__':
    lib=sys.argv[1]; GND=lambda b:b.FindNet('GND')
    p='hsm-board-v6/kicad/HSM6'; u=schematic(p+'.kicad_sch','J7','J12',415.29,-50.8,'KEY CABLE',True)
    b=board(p+'.kicad_pcb',lib,'J7','J12',56.9,115.2,u,'KEY CABLE',True,111.4,116.6,.5,[])
    for d in b.GetDrawings():   # 8 mm longer at the bottom
        if d.GetLayer()==pcbnew.Edge_Cuts:
            s=d.GetShape()
            if s==pcbnew.SHAPE_T_ARC:
                if mm(d.GetStart().y)>100: d.Move(V(0,8))
            else:
                for get,put in((d.GetStart,d.SetStart),(d.GetEnd,d.SetEnd)):
                    q=get()
                    if mm(q.y)>100: put(pcbnew.VECTOR2I(q.x,q.y+MM(8)))
    for z in b.Zones():
        if z.GetNetname() in('GND','+3V3'):
            o=z.Outline()
            for i in range(o.TotalVertices()):
                q=o.CVertex(i)
                if abs(mm(q.y)-109.6)<.01: o.SetVertex(i,pcbnew.VECTOR2I(q.x,MM(117.6)))
    for x,y in((42,115),(46.4,116.4),(49.4,113.4),(66,116.6),(70,113),(76,116.6),(82.8,113),(90,116.6),(97,113),(104,116.6),(111,113),(118,116.6),(124,113.4),(128,116)): via(b,GND(b),x,y,.5,.3)
    text(b,'KEY CABLE, CONTACTS DOWN',76.5,112,1,.15)
    fill(p+'.kicad_pcb',b)
    p='hsm-board-v5c/keys/HSM5c-keys'; u=schematic(p+'.kicad_sch','J1','J2',50.8,0,'CABLE TO MAIN BOARD',False)
    b=board(p+'.kicad_pcb',lib,'J1','J2',64.4,28,u,'CABLE TO MAIN BOARD',False,32.6,30.5,.6,[(60,21.6),(68,24),(64.4,31.2)])
    for d in b.GetDrawings():
        if d.GetClass()=='PCB_TEXT' and d.GetText().startswith('DIY HSM'): d.SetPosition(V(87,30.4)); d.SetTextSize(pcbnew.VECTOR2I(MM(1.3),MM(1.3))); d.SetTextThickness(MM(.2))
        if d.GetClass()=='PCB_TEXT' and d.GetText().startswith('PINS GO'): d.SetText('PIN ROW, IF USED: OTHER SIDE'); d.SetPosition(V(87,32.8))
    text(b,'CABLE, CONTACTS DOWN',64.4,21.6,1,.15)
    fill(p+'.kicad_pcb',b)
