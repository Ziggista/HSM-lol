"""Adds the parts that used to be fitted by hand to both factories' parts and placement lists, so one order covers them:
pin rows, sockets and coin holder on both main boards, and the switches, light and pin row of the key board they share.
Run after gen6_fab.py, from the repository's top folder, with KiCad 9's own Python: python hsm-board-v6/scripts/fit_everything6.py
It can be run again: it replaces its own lines. Part numbers were read from JLCPCB's parts library on 2 January 2027."""
import csv,pcbnew
mm=pcbnew.ToMM
ROW={2:('HX PZ2.54-1x2P ZZ','C32713268'),5:('HX PZ2.54-1x5P ZZ','C32713271'),6:('HX PZ2.54-1x6P ZZ','C32713272')}
MAIN={'J2':ROW[6],'J9':ROW[6],'J8':ROW[5],'J10':ROW[5],'J11':ROW[2],'J3':('PM2.54-1x4PZZ-H8.5','C54876726'),'BT1':('3034TR','C5213768')}
CABLE=('FH12-12S-0.5SH(55)','C88360')   # small flat cable between the boards, on top of both. The 1x12 hole rows, J7 and J1, stay empty
SOCKET={'J7':('KH-2.54FH-1X12P-H8.5','C2905419')}   # the ball board has no cable connector yet
KEYS={'J2':CABLE,'D1':('TLLK4401','C7069644')}   # switches are added below
GONE={'J7','J12'}   # dropped from the old lists before the right one is added
SWITCH=('MX1A-11NW','C3316924')   # Cherry MX Black, 5 pin
def place(f):
    """Centre of the pins (of the body for switches), and JLCPCB's angle. Its one-row parts lie along X at 0, KiCad's along Y; either end may come first."""
    r=f.GetReference(); n=[p for p in f.Pads() if p.GetNumber()]; a=f.GetOrientationDegrees()
    if r.startswith('SW'): c=next(p.GetPosition() for p in f.Pads() if not p.GetNumber() and mm(p.GetDrillSize().x)>3.5)   # the 4 mm middle peg
    elif r=='BT1': c=f.GetPosition()
    elif 'FH12' in str(f.GetFPID().GetLibItemName()): c=f.GetPosition()+pcbnew.VECTOR2I(0,pcbnew.FromMM(.32)); return [r,f'{mm(c.x):.4f}mm',f'{-mm(c.y):.4f}mm','Top',f'{a%360:g}']   # same angle as JLCPCB's own drawing; only used half turned
    else: xs=[p.GetPosition().x for p in n]; ys=[p.GetPosition().y for p in n]; c=pcbnew.VECTOR2I((min(xs)+max(xs))//2,(min(ys)+max(ys))//2)
    if r.startswith('J'): a+=270
    return [r,f'{mm(c.x):.4f}mm',f'{-mm(c.y):.4f}mm','Top',f'{a%360:g}']
def rows(path): 
    with open(path,newline='',encoding='utf-8-sig') as h: return list(csv.reader(h))
def save(path,data):
    with open(path,'w',newline='',encoding='utf-8') as h: csv.writer(h).writerows(data)
def lists(board,parts,old_bom,old_cpl):
    F={f.GetReference():f for f in pcbnew.LoadBoard(board).GetFootprints()}; g={}
    for r,(m,c) in parts.items(): g.setdefault((m,str(F[r].GetFPID().GetLibItemName()),c),[]).append(r)
    bom=[b for b in old_bom if not set(b[1].split(','))&(set(parts)|GONE)]+[[m,','.join(rs),fp,c] for (m,fp,c),rs in g.items()]
    cpl=[c for c in old_cpl if c[0] not in set(parts)|GONE]+[place(F[r]) for r in parts]
    return bom,cpl
NOTE={'J2':'1x6','J9':'1x6','J8':'1x5','J10':'1x5','J11':'1x2'}
def pcbway(board,bom,out_bom,out_cpl,keys=False):
    """PCBWay buys by maker's number and gets KiCad's own angles, because JLCPCB's file is turned to suit JLCPCB's library."""
    F={f.GetReference():f for f in pcbnew.LoadBoard(board).GetFootprints()}; T=[['Line','Designator','Qty per board','Manufacturer part','Package','Fitted by','Note']]; C=[['Designator','Mid X','Mid Y','Layer','Rotation']]
    for n,(m,rs,fp,c) in enumerate(bom[1:],1):
        R=rs.split(','); r=R[0]; note=''
        if r in NOTE and not keys: note=f'Standard {NOTE[r]} pin header, 2.54 mm, straight. Any equal part is fine'
        elif r=='J3': note='1x4 socket, 2.54 mm, 8.5 mm tall. Any equal part is fine'
        elif fp.startswith('Hirose_FH12'): note='Flat cable connector, 0.5 mm, 12 way, contacts at the bottom'
        elif keys and r=='D1': note='3 mm red light, lies flat as printed on the board'
        T.append([n,rs,len(R),m,fp,'factory',note])
        for x in R:
            if keys or x in MAIN or x=='J12': q=place(F[x])
            else: o=F[x].GetPosition(); q=[x,f'{mm(o.x):.4f}mm',f'{-mm(o.y):.4f}mm','Top','']
            q[4]=f'{F[x].GetOrientationDegrees()%360:g}'; C.append(q)
    if not keys: T.append([len(T),'CABLE',1,'05-12-D-0050-A-4-06-4-T-HF','GCT flat cable, 12 way, 0.5 mm, 50 mm, contacts on OPPOSITE sides (type D)','loose','One for each pair of boards. Not soldered: plug it in or pack it with them'])
    save(out_bom,T); save(out_cpl,C); print('PCBWay',len(T)-1,'kinds',len(C)-1,'parts')
if __name__=='__main__':
    for d,n in (('hsm-board-v6','HSM6'),('hsm-board-v6/ball','HSM6B')):
        b,c=lists(f'{d}/kicad/{n}.kicad_pcb',{**MAIN,**({'J12':CABLE} if n=='HSM6' else SOCKET)},rows(f'{d}/fab/bom-jlcpcb.csv'),rows(f'{d}/fab/cpl-jlcpcb.csv'))
        for l in b:   # JLCPCB closed C84681 and lists the same chip under a new number
            if l[1]=='U8': l[3]='C7464026'
        save(f'{d}/fab/bom-jlcpcb.csv',b); save(f'{d}/fab/cpl-jlcpcb.csv',c); print(n,len(b)-1,'kinds',len(c)-1,'parts')
    k='hsm-board-v5c/keys/HSM5c-keys.kicad_pcb'; sw=sorted((f.GetReference() for f in pcbnew.LoadBoard(k).GetFootprints() if f.GetReference().startswith('SW')),key=lambda r:int(r[2:])); assert len(sw)==21
    b,c=lists(k,{**{s:SWITCH for s in sw},**KEYS},[['Comment','Designator','Footprint','JLCPCB Part #']],[['Designator','Mid X','Mid Y','Layer','Rotation']])
    save('hsm-board-v5c/fab/keys-bom-jlcpcb.csv',b); save('hsm-board-v5c/fab/keys-cpl-jlcpcb.csv',c); print('keys',len(b)-1,'kinds',len(c)-1,'parts')
    pcbway(k,b,'hsm-board-v5c/fab/keys-bom-pcbway.csv','hsm-board-v5c/fab/keys-cpl-pcbway.csv',True)
    pcbway('hsm-board-v6/kicad/HSM6.kicad_pcb',rows('hsm-board-v6/fab/bom-jlcpcb.csv'),'hsm-board-v6/fab/bom-pcbway.csv','hsm-board-v6/fab/cpl-pcbway.csv')
