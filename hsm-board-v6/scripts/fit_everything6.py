"""Adds the parts that used to be fitted by hand to both factories' parts and placement lists, so one order covers them:
pin rows, sockets and coin holder on both main boards, and the switches, light and pin row of the key board they share.
Run after gen6_fab.py, from the repository's top folder, with KiCad 9's own Python: python hsm-board-v6/scripts/fit_everything6.py
It can be run again: it replaces its own lines. Part numbers were read from JLCPCB's parts library on 2 January 2027."""
import csv,pcbnew
mm=pcbnew.ToMM
ROW={2:('HX PZ2.54-1x2P ZZ','C32713268'),5:('HX PZ2.54-1x5P ZZ','C32713271'),6:('HX PZ2.54-1x6P ZZ','C32713272')}
MAIN={'J2':ROW[6],'J9':ROW[6],'J8':ROW[5],'J10':ROW[5],'J11':ROW[2],'J3':('PM2.54-1x4PZZ-H8.5','C54876726'),'J7':('KH-2.54FH-1X12P-H8.5','C2905419'),'BT1':('3034TR','C5213768')}
KEYS={'J1':('HC-PZ254-11.5L-1x12PZ','C27985195'),'D1':('TLLK4401','C7069644')}   # switches are added below
SWITCH=('MX1A-11NW','C3316924')   # Cherry MX Black, 5 pin
def place(f,bottom=False):
    """Centre of the pins (of the body for switches), and JLCPCB's angle. Its one-row parts lie along X at 0, KiCad's along Y; either end may come first."""
    r=f.GetReference(); n=[p for p in f.Pads() if p.GetNumber()]; a=f.GetOrientationDegrees()
    if r.startswith('SW'): c=next(p.GetPosition() for p in f.Pads() if not p.GetNumber() and mm(p.GetDrillSize().x)>3.5)   # the 4 mm middle peg
    elif r=='BT1': c=f.GetPosition()
    else: xs=[p.GetPosition().x for p in n]; ys=[p.GetPosition().y for p in n]; c=pcbnew.VECTOR2I((min(xs)+max(xs))//2,(min(ys)+max(ys))//2)
    if r.startswith('J'): a+=270
    return [r,f'{mm(c.x):.4f}mm',f'{-mm(c.y):.4f}mm','Bottom' if bottom else 'Top',f'{a%360:g}']
def rows(path): 
    with open(path,newline='',encoding='utf-8-sig') as h: return list(csv.reader(h))
def save(path,data):
    with open(path,'w',newline='',encoding='utf-8') as h: csv.writer(h).writerows(data)
def lists(board,parts,old_bom,old_cpl):
    F={f.GetReference():f for f in pcbnew.LoadBoard(board).GetFootprints()}; g={}
    for r,(m,c) in parts.items(): g.setdefault((m,str(F[r].GetFPID().GetLibItemName()),c),[]).append(r)
    bom=[b for b in old_bom if not set(b[1].split(','))&set(parts)]+[[m,','.join(rs),fp,c] for (m,fp,c),rs in g.items()]
    cpl=[c for c in old_cpl if c[0] not in parts]+[place(F[r],board.endswith('keys.kicad_pcb') and r=='J1') for r in parts]
    return bom,cpl
NOTE={'J2':'1x6','J9':'1x6','J8':'1x5','J10':'1x5','J11':'1x2'}
def pcbway(board,bom,out_bom,out_cpl,bottom=()):
    """PCBWay buys by maker's number and gets KiCad's own angles, because JLCPCB's file is turned to suit JLCPCB's library."""
    F={f.GetReference():f for f in pcbnew.LoadBoard(board).GetFootprints()}; T=[['Line','Designator','Qty per board','Manufacturer part','Package','Fitted by','Note']]; C=[['Designator','Mid X','Mid Y','Layer','Rotation']]
    for n,(m,rs,fp,c) in enumerate(bom[1:],1):
        R=rs.split(','); r=R[0]; note='Bottom side' if r in bottom else ''
        if r in NOTE: note=f'Standard {NOTE[r]} pin header, 2.54 mm, straight. Any equal part is fine'
        elif r=='J3': note='1x4 socket, 2.54 mm, 8.5 mm tall. Any equal part is fine'
        elif r=='J7': note='1x12 SOCKET, 2.54 mm, 8.5 mm tall. Any equal part is fine'
        elif bottom and r=='J1': note='Standard 1x12 pin header, 2.54 mm, straight, on the BOTTOM side. Any equal part is fine'
        elif bottom and r=='D1': note='3 mm red light, lies flat as printed on the board'
        T.append([n,rs,len(R),m,fp,'factory',note])
        for x in R:
            if bottom or x in MAIN: q=place(F[x],x in bottom)
            else: o=F[x].GetPosition(); q=[x,f'{mm(o.x):.4f}mm',f'{-mm(o.y):.4f}mm','Top','']
            q[4]=f'{F[x].GetOrientationDegrees()%360:g}'; C.append(q)
    save(out_bom,T); save(out_cpl,C); print('PCBWay',len(T)-1,'kinds',len(C)-1,'parts')
if __name__=='__main__':
    for d,n in (('hsm-board-v6','HSM6'),('hsm-board-v6/ball','HSM6B')):
        b,c=lists(f'{d}/kicad/{n}.kicad_pcb',MAIN,rows(f'{d}/fab/bom-jlcpcb.csv'),rows(f'{d}/fab/cpl-jlcpcb.csv'))
        for l in b:   # JLCPCB closed C84681 and lists the same chip under a new number
            if l[1]=='U8': l[3]='C7464026'
        save(f'{d}/fab/bom-jlcpcb.csv',b); save(f'{d}/fab/cpl-jlcpcb.csv',c); print(n,len(b)-1,'kinds',len(c)-1,'parts')
    k='hsm-board-v5c/keys/HSM5c-keys.kicad_pcb'; sw=sorted((f.GetReference() for f in pcbnew.LoadBoard(k).GetFootprints() if f.GetReference().startswith('SW')),key=lambda r:int(r[2:])); assert len(sw)==21
    b,c=lists(k,{**{s:SWITCH for s in sw},**KEYS},[['Comment','Designator','Footprint','JLCPCB Part #']],[['Designator','Mid X','Mid Y','Layer','Rotation']])
    save('hsm-board-v5c/fab/keys-bom-jlcpcb.csv',b); save('hsm-board-v5c/fab/keys-cpl-jlcpcb.csv',c); print('keys',len(b)-1,'kinds',len(c)-1,'parts')
    pcbway(k,b,'hsm-board-v5c/fab/keys-bom-pcbway.csv','hsm-board-v5c/fab/keys-cpl-pcbway.csv',('J1',))
    pcbway('hsm-board-v6/kicad/HSM6.kicad_pcb',rows('hsm-board-v6/fab/bom-jlcpcb.csv'),'hsm-board-v6/fab/bom-pcbway.csv','hsm-board-v6/fab/cpl-pcbway.csv')
