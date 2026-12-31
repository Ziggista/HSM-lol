"""Parts list and placement files for version 5b. python3 tools/gen5b_fab.py <pos.csv> <board> <out folder>
Every factory part is on the back. Angles in the placement file are design5b.py's (as seen from the back) turned to JLCPCB's library angle, then written the way JLCPCB wants a bottom side."""
import sys,csv,re; sys.path.insert(0,'tools')
from k import parse,kids
from design5b import P,W
pos={x['Ref']:x for x in csv.DictReader(open(sys.argv[1]))}; o=sys.argv[3]; b=parse(open(sys.argv[2]).read()); J={}
for f in kids(b,'footprint'):
    r={p[1]:p[2] for p in kids(f,'property')}['Reference']; J[r]=len([p for p in kids(f,'pad') if p[1]])
key=lambda r:(re.sub(r'\d','',r),int(re.sub(r'\D','',r)))
fit=sorted((r for r in P if P[r][9]),key=key); assert set(fit)==set(pos),set(fit)^set(pos)
JR={**{u:270 for u in('U1','U2','U3','U4','U5','U6','U7','U8','U11','D4')},**{u:180 for u in('U9','D5','D6','D7')}}; JO={'J1':(1.57,0),'J4':(-1.57,0)}
if __name__=='__main__':
    g={}
    for r in fit: g.setdefault((P[r][4],P[r][3],P[r][2].split(':')[1]),[]).append(r)
    with open(f'{o}/bom-jlcpcb.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Comment','Designator','Footprint','JLCPCB Part #']); [w.writerow([m,','.join(rs),fp,c]) for (c,m,fp),rs in g.items()]
    hand=[('SW11-SW30,SW31',21,'5-pin MX key switch, e.g. Gateron Milky Yellow','through hole, front'),('J3',1,'1x4 socket, 2.54 mm, 8.5 mm tall','through hole, front'),('J5',1,'2x6 socket, 2.54 mm, 8.5 mm tall','through hole, back'),('D1,D2',2,'3 mm LED, green and red','through hole, front'),('BT1',1,'Keystone 3034, CR2032 holder','surface tabs, back')]
    with open(f'{o}/bom-pcbway.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Line','Designator','Qty per board','Manufacturer part','Package','Fitted by']); n=0
        for (c,m,fp),rs in g.items(): n+=1; w.writerow([n,','.join(rs),len(rs),m,fp,'factory'])
        for d,q,m,fp in hand: n+=1; w.writerow([n,d,q,m,fp,'by hand'])
    with open(f'{o}/cpl-jlcpcb.csv','w',newline='') as h:
        w=csv.writer(h); w.writerow(['Designator','Mid X','Mid Y','Layer','Rotation'])
        for r in fit:
            x=pos[r]; dx,dy=JO.get(r,(0,0)); w.writerow([r,f"{float(x['PosX'])+dx:.4f}mm",f"{float(x['PosY'])+dy:.4f}mm",'Bottom',f"{(P[r][7]+JR.get(r,0))%360:g}"])
    print(len(g),'part types',len(fit),'parts',sum(J[r] for r in fit),'joints'); print([(c,m,len(rs)) for (c,m,fp),rs in g.items()])
