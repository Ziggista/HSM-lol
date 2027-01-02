"""Parts and placement lists for both factories, from the finished board. Run with KiCad 9's Python from the repository's top folder."""
import csv,sys,pcbnew
mm=pcbnew.ToMM; D='hsm-board-v6/soft-keys/'; F={f.GetReference():f for f in pcbnew.LoadBoard(D+'kicad/HSM6-soft-keys.kicad_pcb').GetFootprints()}
sw=sorted(r for r in F if r[:2]=='SW'); PARTS=[('TS-1103ST-B-B',sw,'C561240','XKB tact switch, 12 x 12 x 7.3 mm, surface mount, 3.8 mm square stem, 160 gf, no locating pins. Ask before replacing'),('KT-0603R',['D1'],'C2286','Red light, 0603. Any equal part is fine'),('FH12-12S-0.5SH(55)',['J2'],'C88360','Flat cable connector, 0.5 mm, 12 way, contacts at the bottom')]
def at(r,turn=True):
    f=F[r]; c=f.GetPosition()
    if r=='J2' and turn: c=c+pcbnew.VECTOR2I(0,pcbnew.FromMM(.32))   # the middle of JLCPCB's own drawing of it
    return [r,f'{mm(c.x):.4f}mm',f'{-mm(c.y):.4f}mm','Top',f'{f.GetOrientationDegrees()%360:g}']
def save(n,rows):
    with open(D+'fab/'+n,'w',newline='',encoding='utf-8') as h: csv.writer(h).writerows(rows)
name=lambda r:str(F[r].GetFPID().GetLibItemName()); refs=[r for p in PARTS for r in p[1]]
save('bom-jlcpcb.csv',[['Comment','Designator','Footprint','JLCPCB Part #']]+[[m,','.join(r),name(r[0]),c] for m,r,c,_ in PARTS])
save('bom-pcbway.csv',[['Line','Designator','Qty per board','Manufacturer part','Package','Fitted by','Note']]+[[i+1,','.join(r),len(r),m,name(r[0]),'factory',n] for i,(m,r,c,n) in enumerate(PARTS)])
for n in('jlcpcb','pcbway'): save(f'cpl-{n}.csv',[['Designator','Mid X','Mid Y','Layer','Rotation']]+[at(r) for r in refs])
assert set(refs)=={r for r,f in F.items() if not f.IsExcludedFromBOM()}; print(len(refs),'parts a board')
