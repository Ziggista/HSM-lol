"""Adds the parts that used to be fitted by hand to JLCPCB's parts and placement lists, so one order covers them:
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
if __name__=='__main__':
    for d,n in (('hsm-board-v6','HSM6'),('hsm-board-v6/ball','HSM6B')):
        b,c=lists(f'{d}/kicad/{n}.kicad_pcb',MAIN,rows(f'{d}/fab/bom-jlcpcb.csv'),rows(f'{d}/fab/cpl-jlcpcb.csv'))
        if n=='HSM6':   # JLCPCB buys the memory from Mouser for you. With no number it is matched by name
            for l in b:
                if l[1]=='U13': l[0],l[3]='APS6408L-3OBMX-BA',''
        for l in b:   # JLCPCB closed C84681 and lists the same chip under a new number
            if l[1]=='U8': l[3]='C7464026'
        save(f'{d}/fab/bom-jlcpcb.csv',b); save(f'{d}/fab/cpl-jlcpcb.csv',c); print(n,len(b)-1,'kinds',len(c)-1,'parts')
    k='hsm-board-v5c/keys/HSM5c-keys.kicad_pcb'; sw=sorted((f.GetReference() for f in pcbnew.LoadBoard(k).GetFootprints() if f.GetReference().startswith('SW')),key=lambda r:int(r[2:])); assert len(sw)==21
    b,c=lists(k,{**{s:SWITCH for s in sw},**KEYS},[['Comment','Designator','Footprint','JLCPCB Part #']],[['Designator','Mid X','Mid Y','Layer','Rotation']])
    save('hsm-board-v5c/fab/keys-bom-jlcpcb.csv',b); save('hsm-board-v5c/fab/keys-cpl-jlcpcb.csv',c); print('keys',len(b)-1,'kinds',len(c)-1,'parts')
