"""Parts list and placement files for version 5a. python3 tools/gen5a_fab.py <pos.csv> <board> <out folder>"""
import sys,csv,re; sys.path.insert(0,'tools')
from k import parse,kids
from design5a import P
pos={x['Ref']:x for x in csv.DictReader(open(sys.argv[1]))}; o=sys.argv[3]; b=parse(open(sys.argv[2]).read()); J={}
for f in kids(b,'footprint'):
    r={p[1]:p[2] for p in kids(f,'property')}['Reference']; J[r]=len([p for p in kids(f,'pad') if p[1]])
key=lambda r:(re.sub(r'\d','',r),int(re.sub(r'\D','',r)))
fit=sorted((r for r in P if P[r][9]),key=key); assert set(fit)==set(pos),set(fit)^set(pos)
# KiCad angle to JLCPCB library angle, carried over from version 5. U1, U7, U8, U9, U10, D3 to D7, Y2 and Y1 must be checked in the preview.
JR={u:270 for u in('U2','U3','U4','U5','U6','U7','U8','U9','U10')}; JO={'J1':(-1.57,0)}
g={}
for r in fit: g.setdefault((P[r][4],P[r][3],P[r][2].split(':')[1]),[]).append(r)
with open(f'{o}/bom-jlcpcb.csv','w',newline='') as h:
    w=csv.writer(h); w.writerow(['Comment','Designator','Footprint','JLCPCB Part #']); [w.writerow([m,','.join(rs),fp,c]) for (c,m,fp),rs in g.items()]
with open(f'{o}/bom-pcbway.csv','w',newline='') as h:
    w=csv.writer(h); w.writerow(['Line','Designator','Qty per board','Manufacturer part','Package','Fitted by']); n=0
    for (c,m,fp),rs in g.items(): n+=1; w.writerow([n,','.join(rs),len(rs),m,fp,'factory'])
    w.writerow([n+1,'J3',1,'54602-908LF','RJ45 through hole','by hand']); w.writerow([n+2,'J4',1,'1x4 socket, 2.54 mm','through hole','by hand']); w.writerow([n+3,'J5,J6',2,'2x6 socket, 2.54 mm, 8.5 mm tall','through hole','by hand']); w.writerow([n+5,'J7',1,'2x10 boxed ribbon cable header, 2.54 mm','through hole','by hand']); w.writerow([n+4,'BT1',1,'Keystone 3034, CR2032 holder','surface tabs','by hand'])
with open(f'{o}/cpl-jlcpcb.csv','w',newline='') as h:
    w=csv.writer(h); w.writerow(['Designator','Mid X','Mid Y','Layer','Rotation'])
    for r in fit:
        x=pos[r]; dx,dy=JO.get(r,(0,0)); w.writerow([r,f"{float(x['PosX'])+dx:.4f}mm",f"{float(x['PosY'])+dy:.4f}mm",'Top',f"{(float(x['Rot'])+JR.get(r,0))%360:g}"])
print(len(g),'part types',len(fit),'parts',sum(J[r] for r in fit),'joints'); print([(c,m,len(rs)) for (c,m,fp),rs in g.items()])
