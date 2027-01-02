"""Joins the 100-leg board and the key board with a small flat cable: one connector on the top of each, J12 and J2.
Ran once, on 2 January 2027, after factory_fixes6.py, from the repository's top folder with KiCad 9's own Python:
  python hsm-board-v6/scripts/add_cable6.py <KiCad's Connector_FFC-FPC.pretty>
The cable leaves the key board's top edge, bends under it and comes back to the main board, so its contacts must be on OPPOSITE sides.
The old 1x12 hole rows stay, wired to the same signals, so a key board still works with boards that have no cable connector.
The main board grows by 5 mm at the bottom, under the key board.
Both connectors open about 3 mm from the key board's top edge, so any standard length from 30 mm up should reach. The parts list has 101 mm.
It needs the boards as they were before this script: git checkout 946a3665 -- hsm-board-v6/kicad hsm-board-v5c/keys"""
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
def board(path,lib,old,new,cx,y0,uid,value,mpn,pitch,vd,gone,skip=()):
    """Signals leave the pin row on the back, run right in steps, and come up through holes just below the connector's pads."""
    b=pcbnew.LoadBoard(path); F={f.GetReference():f for f in b.GetFootprints()}; H=sorted((p for p in F[old].Pads()),key=lambda p:int(p.GetNumber()))
    f=pcbnew.FootprintLoad(lib,FP); f.SetFPID(pcbnew.LIB_ID('Connector_FFC-FPC',FP)); f.SetReference(new); f.SetValue(value); f.SetPath(pcbnew.KIID_PATH('/'+uid)); b.Add(f)
    f.SetPosition(V(cx,y0)); f.SetOrientationDegrees(180); f.Reference().SetVisible(False)
    if mpn: f.SetField('MPN',MPN); f.GetFieldByName('MPN').SetVisible(False); f.GetFieldByName('MPN').SetLayer(pcbnew.F_Fab)
    for p in f.Pads():
        if p.GetNumber()!='MP': p.SetNet(H[12-int(p.GetNumber())].GetNet())
    for t in list(b.GetTracks()):
        if t.Type()==pcbnew.PCB_VIA_T and any(abs(mm(t.GetPosition().x)-x)<.02 and abs(mm(t.GetPosition().y)-y)<.02 for x,y in gone): assert t.GetNetname()=='GND'; b.Delete(t)
    hy=mm(H[0].GetPosition().y); pady=y0+2.5; viay=pady+5.5*(pitch-.5)+.45; top=max(k for k in range(11) if k not in skip)
    for k in range(11):   # the twelfth is ground
        net=H[k].GetNet(); hx=mm(H[k].GetPosition().x); vx=cx+pitch*(k-5.5); px=cx+.5*(k-5.5); y=hy+1.075+.3*(top-k)
        line(b,net,pcbnew.F_Cu,[(vx,viay),(vx,pady+abs(vx-px)+.1),(px,pady+.1),(px,pady-.3)])
        if k not in skip: line(b,net,pcbnew.B_Cu,[(hx,hy),(hx,y),(vx,y),(vx,viay)]); via(b,net,vx,viay,vd,.3)
    return b,viay
def fill(path,b):
    for z in b.Zones(): z.UnFill()
    pcbnew.SaveBoard(path,b); b=pcbnew.LoadBoard(path); b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); pcbnew.SaveBoard(path,b)
if __name__=='__main__':
    lib=sys.argv[1]; GND=lambda b:b.FindNet('GND')
    p='hsm-board-v6/kicad/HSM6'; u=schematic(p+'.kicad_sch','J7','J12',415.29,-50.8,'KEY CABLE',True)
    b,_=board(p+'.kicad_pcb',lib,'J7','J12',85.7,110.4,u,'KEY CABLE',True,.66,.5,[(78.4,108.8),(82.8,108.8),(87.2,108.8)])
    line(b,GND(b),pcbnew.F_Cu,[(88.45,112.7),(89.9,112.7)]); via(b,GND(b),89.9,112.7,.5,.3)
    for d in b.GetDrawings():   # 5 mm longer at the bottom
        if d.GetLayer()==pcbnew.Edge_Cuts:
            s=d.GetShape()
            if s==pcbnew.SHAPE_T_ARC:
                if mm(d.GetStart().y)>100: d.Move(V(0,5))
            else:
                for get,put in((d.GetStart,d.SetStart),(d.GetEnd,d.SetEnd)):
                    q=get()
                    if mm(q.y)>100: put(pcbnew.VECTOR2I(q.x,q.y+MM(5)))
    for z in b.Zones():
        if z.GetNetname() in('GND','+3V3'):
            o=z.Outline()
            for i in range(o.TotalVertices()):
                q=o.CVertex(i)
                if abs(mm(q.y)-109.6)<.01: o.SetVertex(i,pcbnew.VECTOR2I(q.x,MM(114.6)))
    for x in (42,50,58,66,74,95,103,111,119,127): via(b,GND(b),x,113.4,.5,.3)
    text(b,'KEY CABLE, CONTACTS DOWN',62,112,1,.15)
    fill(p+'.kicad_pcb',b)
    p='hsm-board-v5c/keys/HSM5c-keys'; u=schematic(p+'.kicad_sch','J1','J2',50.8,0,'CABLE TO MAIN BOARD',False)
    b,vy=board(p+'.kicad_pcb',lib,'J1','J2',93.2,18.95,u,'CABLE TO MAIN BOARD',False,.8,.6,[(97.6,23.2)],(0,10)); N=b.FindNet; F=pcbnew.F_Cu
    for t in list(b.GetTracks()):   # two front tracks that the connector and the moved light replace
        q=(t.GetNetname(),*(round(mm(v),1) for v in(*t.GetStart(),*t.GetEnd())))
        if q in(('/BTN_OK',111.6,17.8,83.2,17.8),('/KEY_LED',94.6,21.4,84.4,21.4),('/KEY_LED',94.6,21.5,94.6,21.4)): b.Delete(t)
    line(b,N('/BTN_OK'),F,[(83.2,17.8),(85.6,17.8),(87.4,16),(99,16),(100.8,17.8),(111.6,17.8)],.25)
    line(b,N('/BTN_OK'),F,[(100.8,17.8),(100.8,vy-.6),(100.2,vy),(96.8,vy)])
    line(b,N('/KEY_LED'),F,[(84.4,21.4),(88.8-(vy-21.4),21.4),(88.8,vy)]); via(b,N('/KEY_LED'),88.8,vy,.6,.3)
    line(b,N('/KEY_LED'),pcbnew.B_Cu,[(88.8,vy),(88.8+27.46-vy,27.46),(94.6,27.46)])
    line(b,GND(b),F,[(95.95,21.2),(97.2,21.2)]); via(b,GND(b),97.2,21.2,.6,.3)
    for f in b.GetFootprints():
        if f.GetReference()=='D1': f.Move(V(0,6))   # the light makes room
    for d in b.GetDrawings():
        if d.GetClass()=='PCB_TEXT' and d.GetText() in('LIVE','LED, FLAT SIDE DOWN'): d.Move(V(0,6 if d.GetText()=='LIVE' else 4.1))
        if d.GetClass()=='PCB_TEXT' and d.GetText().startswith('PINS GO'): d.SetText('PIN ROW, IF USED: OTHER SIDE')
    text(b,'CABLE, CONTACTS DOWN',93.6,24.9,.8,.12)
    fill(p+'.kicad_pcb',b)
