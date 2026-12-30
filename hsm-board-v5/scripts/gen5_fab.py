"""BOM and placement files for version 5, with and without the screen parts. python3 tools/gen5_fab.py <pos.csv> <board> <out folder>"""
import sys,csv,re; sys.path.insert(0,'tools')
from k import parse,kids
from design5 import P,SCREEN
pos={x['Ref']:x for x in csv.DictReader(open(sys.argv[1]))}; o=sys.argv[3]; b=parse(open(sys.argv[2]).read()); J={}
for f in kids(b,'footprint'):
    r={p[1]:p[2] for p in kids(f,'property')}['Reference']; J[r]=len([p for p in kids(f,'pad') if p[1]])
key=lambda r:(re.sub(r'\d','',r),int(re.sub(r'\D','',r)))
fit=sorted((r for r in P if P[r][9]),key=key); assert set(fit)==set(pos),set(fit)^set(pos)
# KiCad angle to JLCPCB library angle: worked out for version 3 and 4 from JLCPCB's own footprints. U1 and Y1 are new and must be checked in the preview.
JR={'U2':270,'U3':270,'U4':270,'U5':270,'U6':270}; JO={'J1':(-1.57,0)}
for tag,out in(('',set()),('-no-screen',SCREEN)):
    refs=[r for r in fit if r not in out]; g={}
    for r in refs: g.setdefault((P[r][4],P[r][1] if P[r][0].startswith('Device:') and P[r][0]!='Device:LED' or r[0]=='Y' else P[r][3],P[r][2].split(':')[1]),[]).append(r)
    with open(f'{o}/bom-jlcpcb{tag}.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Comment','Designator','Footprint','JLCPCB Part #']); [w.writerow([v,','.join(rs),fp,c]) for (c,v,fp),rs in g.items()]
    with open(f'{o}/cpl-jlcpcb{tag}.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Designator','Mid X','Mid Y','Layer','Rotation'])
        for r in refs:
            x=pos[r]; dx,dy=JO.get(r,(0,0)); w.writerow([r,f"{float(x['PosX'])+dx:.4f}mm",f"{float(x['PosY'])+dy:.4f}mm",'Top',f"{(float(x['Rot'])+JR.get(r,0))%360:g}"])
    print(tag or 'with screen',len(g),'part types',len(refs),'parts',sum(J[r] for r in refs),'joints')
