# place JLC library pads with the CPL and compare against the board's copper pads
import csv,re,math; src=open('/tmp/work/rot.py').read().split("T={")[0]; exec(src)
T={'U2':'C51118','U3':'C22396240','U4':'C22396240','U5':'C7519','U6':'C22461249','U14':'C41378174','D1':'C12624','D2':'C2286','J1':'C165948','L1':'C42411119','Y1':'C7294549','SW3':'C221682','RESET1':'C221682','USBDEV1':'C221682'}
C={r['Designator']:r for r in csv.DictReader(open('/tmp/kc/out3/cpl-jlcpcb.csv'))}
for ref,c in T.items():
    pk=res[c]['packageDetail']['dataStr']; h=pk['head']; r=C[ref]; X0=float(r['Mid X'][:-2]); Y0=-float(r['Mid Y'][:-2]); a=math.radians(float(r['Rotation']))
    fpblk=[f for f in re.split(r'\n\t\(footprint ',b)[1:] if f'"Reference" "{ref}"' in f][0]; at=[float(x) for x in re.search(r'\n\t\t\(at ([^)]*)\)',fpblk)[1].split()]; k=math.radians(at[2] if len(at)>2 else 0)
    K=[(n,at[0]+R(x,y,k)[0],at[1]+R(x,y,k)[1]) for n,x,y in F[ref][1]]
    worst=0; mism=[]
    for s in pk['shape']:
        q=s.split('~')
        if q[0]!='PAD': continue
        x,y=R((float(q[2])-float(h['x']))*.254,(float(q[3])-float(h['y']))*.254,a); x+=X0;y+=Y0
        d,n=min((math.hypot(x-u,y-v),n) for n,u,v in K); worst=max(worst,d)
        if n!=q[8]: mism.append((q[8],n))
    print(ref,'worst pad offset mm',round(worst,2),'pin-name differences',mism)
