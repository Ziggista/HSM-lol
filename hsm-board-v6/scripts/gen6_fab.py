"""Parts list and placement files for board family 6. python3 tools/gen6_fab.py <pos.csv> <board> <out folder>
Every factory part is on the top. Angles in the placement file are design6.py's, turned to JLCPCB's library angle. The W72, U10, and the memory chip, U13, keep KiCad's angle, because JLCPCB publishes no footprint for them: check both before paying."""
import sys,csv,re; sys.path.insert(0,'tools')
from k import parse,kids
from design6 import P,W
pos={x['Ref']:x for x in csv.DictReader(open(sys.argv[1]))}; o=sys.argv[3]; b=parse(open(sys.argv[2]).read()); J={}
for f in kids(b,'footprint'):
    r={p[1]:p[2] for p in kids(f,'property')}['Reference']; J[r]=len([p for p in kids(f,'pad') if p[1]])
key=lambda r:(re.sub(r'\d','',r),int(re.sub(r'\D','',r)))
fit=sorted((r for r in P if P[r][9]),key=key); assert set(fit)==set(pos),set(fit)^set(pos)
JR={**{u:270 for u in('U1','U3','U4','U5','U6','U8','U11','U12','SW4')},**{u:180 for u in('D5','D6','D7','D8','D9','Q1','Q2','U2')}}; JO={'J1':(-1.57,0),'J4':(1.57,0)}
P['U13']=(*P['U13'][:3],'APS6408L-3OBM-BA or APS6408L-3OBMX-BA','C5274125',*P['U13'][5:])   # JLCPCB lists it only as a part you send in
if __name__=='__main__':
    g={}
    for r in fit: g.setdefault((P[r][4],P[r][3],P[r][2].split(':')[1]),[]).append(r)
    with open(f'{o}/bom-jlcpcb.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Comment','Designator','Footprint','JLCPCB Part #']); [w.writerow([m,','.join(rs),fp,c]) for (c,m,fp),rs in g.items()]
    hand=[('J3',1,'1x4 socket, 2.54 mm, 8.5 mm tall','through hole, top'),('J7',1,'1x12 socket, 2.54 mm, 8.5 mm tall','through hole, top'),('BT1',1,'Keystone 3034, CR2032 holder','surface tabs, top')]
    with open(f'{o}/bom-pcbway.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Line','Designator','Qty per board','Manufacturer part','Package','Fitted by']); n=0
        for (c,m,fp),rs in g.items(): n+=1; w.writerow([n,','.join(rs),len(rs),m,fp,'factory'])
        for d,q,m,fp in hand: n+=1; w.writerow([n,d,q,m,fp,'by hand'])
    with open(f'{o}/cpl-jlcpcb.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Designator','Mid X','Mid Y','Layer','Rotation'])
        for r in fit:
            x=pos[r]; dx,dy=JO.get(r,(0,0)); w.writerow([r,f"{float(x['PosX'])+dx:.4f}mm",f"{float(x['PosY'])+dy:.4f}mm",'Top',f"{(P[r][7]+JR.get(r,0))%360:g}"])
    print(len(g),'part types',len(fit),'parts',sum(J[r] for r in fit),'joints'); print([(c,m,len(rs)) for (c,m,fp),rs in g.items()])
