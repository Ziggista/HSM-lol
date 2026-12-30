import sys,csv,re; sys.path.insert(0,'tools')
from k import parse,kids
b=parse(open('v4/RP2354.kicad_pcb').read())
L={'5034800800':('C293338','Molex 5034800800'),'AO3401A':('C15127','AO3401A'),'0402WGF220JTCE':('C25092','22R'),'KT-0603G':('C12624','Green LED'),'CF4012M00010001':('C7294549','12MHz 10pF CF4012M00010001'),'MCXW727AMFTBT':('C49310187','MCXW727AMFTBT'),'CL05A105KA5NQNC':('C52923','1uF 25V'),'SE052F2HN2/Z019HJ':('C22461249','SE052F2HN2/Z019HJ'),'0402WGF4701TCE':('C25900','4.7k'),'0402B223K500NT':('C1532','22nF'),'19-217/GHC-YR1S2/3T':('C72043','Green LED'),'KT-0603R':('C2286','Red LED'),'0402WGF1001TCE':('C11702','1k'),'SMD0805-050':('C66452','500mA 6V PTC fuse'),'M95P08-IXMNT/E':('C22396240','M95P08-IXMNT/E'),'USBLC6-2SC6':('C7519','USBLC6-2SC6'),'TYPE-C-31-M-12':('C165948','TYPE-C-31-M-12'),'0402WGF1002TCE':('C25744','10k'),'SC1511(13)-A4':('C41378174','RP2354A'),'ABM8-272-T3':('C20625731','12MHz ABM8-272-T3'),'AOTA-B201610S3R3-101-T':('C42411119','3.3uH AOTA-B201610S3R3-101-T'),'AP2112K-3.3TRG1':('C51118','AP2112K-3.3'),'KMR241G LFS':('C221682','KMR241GLFS'),'3341':('C22439302','APA102-2020'),'RC0402FR-0727RL':('C138021','27R'),'RC0402FR-0733RL':('C25105','33R'),'CL05B104KA5NNNC':('C1525','100nF'),'GRM155D80E475ME47J':('C23733','4.7uF 10V'),'CL05A475MP5NRNC':('C23733','4.7uF 10V'),'RC0402FR-075K1L':('C25905','5.1k'),'RT0603FRE101KL':('C21190','1k'),'CL10C150JB8NNNC':('C1644','15pF')}
SKIP={'Y2','TP1','TP2','TP3'}; fp={};joints=0
for f in kids(b,'footprint'):
    pr={p[1]:p[2] for p in kids(f,'property')}
    r=pr['Reference']
    if r in('J2','J3','J4') or r[0]=='H' or r in SKIP: continue
    fp[r]=(L[pr['MPN'].strip()],f[1].split(':')[-1]); joints+=len([p for p in kids(f,'pad') if p[1] and any('Paste' in x or 'Cu' in x for l in kids(p,'layers') for x in l[1:])])
g={}
for r,((c,v),p) in fp.items(): g.setdefault((c,v,p),[]).append(r)
key=lambda r:(re.sub(r'\d','',r),int(re.sub(r'\D','',r) or 0))
SCREEN={'J5','Q1','R80','R81','C80','SW4'}   # left out of the files for boards without a screen
o='out4'; import os; os.makedirs(o,exist_ok=True)
for tag,out_ in(('',set()),('-no-screen',SCREEN)):
  with open(o+f'/bom-jlcpcb{tag}.csv','w',newline='') as h:
    w=csv.writer(h); w.writerow(['Comment','Designator','Footprint','JLCPCB Part #'])
    for (c,v,p),rs in sorted(g.items(),key=lambda x:key(sorted(x[1],key=key)[0])):
        rs=[r for r in rs if r not in out_]
        if rs: w.writerow([v,','.join(sorted(rs,key=key)),p,c])
pos={x['Ref']:x for x in csv.DictReader(open('pos4.csv'))}
for tag,out_ in(('',set()),('-no-screen',SCREEN)):
  with open(o+f'/cpl-jlcpcb{tag}.csv','w',newline='') as h:
    w=csv.writer(h); w.writerow(['Designator','Mid X','Mid Y','Layer','Rotation'])
    # KiCad angle to JLCPCB library angle, worked out by rot.py from JLCPCB/EasyEDA footprints on 30 December 2026
    JR={'U2':270,'U3':270,'U4':270,'U5':270,'U6':270,'L1':180}; JO={'J1':(-1.57,0)}
    for r in sorted(set(fp)-out_,key=key):
        x=pos[r]; dx,dy=JO.get(r,(0,0)); w.writerow([r,f"{float(x['PosX'])+dx:.4f}mm",f"{float(x['PosY'])+dy:.4f}mm",'Top',f"{(float(x['Rot'])+JR.get(r,0))%360:g}"])
print(open(o+'/bom-jlcpcb.csv').read()); print(len(fp),'parts',joints,'joints'); print(set(pos)-set(fp))
