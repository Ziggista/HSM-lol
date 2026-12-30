import json,glob,re,math,itertools
res={}
for f in glob.glob('/tmp/claude-tool-results/*/*'):
    try: d=json.load(open(f))
    except Exception: continue
    for r in d.get('results',[]):
        m=re.search(r'easyeda.com/api/products/(C\d+)',r['url'])
        if m and r.get('full_content'):
            try: res[m[1]]=json.loads(r['full_content'])['result']
            except Exception as e: print(m[1],'bad json',e,r['full_content'][:200])
b=open('/tmp/kc/v3/RP2354.kicad_pcb').read(); F={}
for fp in re.split(r'\n\t\(footprint ',b)[1:]:
    ref=re.search(r'"Reference" "([^"]*)"',fp)[1]; at=[float(x) for x in re.search(r'\n\t\t\(at ([^)]*)\)',fp)[1].split()]; rot=at[2] if len(at)>2 else 0
    P=[]
    for n,x,y in re.findall(r'\(pad "([^"]+)" \w+ \w+\s+\(at ([-\d.]+) ([-\d.]+)',fp): P.append((n,float(x),float(y)))
    F[ref]=(rot,P)
R=lambda x,y,t:(x*math.cos(t)+y*math.sin(t),-x*math.sin(t)+y*math.cos(t))  # ccw on screen, y down
T={'U2':'C51118','U3':'C22396240','U5':'C7519','U6':'C22461249','U14':'C41378174','D1':'C12624','D2':'C2286','J1':'C165948','L1':'C42411119','Y1':'C7294549','SW3':'C221682','RESET1':'C221682','USBDEV1':'C221682'}
for ref,c in T.items():
    if c not in res: print(ref,c,'no data'); continue
    pk=(res[c].get('packageDetail') or {}).get('dataStr')
    if not pk: print(ref,c,'no footprint'); continue
    h=pk['head']; ox,oy=float(h['x']),float(h['y']); E=[]
    for s in pk['shape']:
        q=s.split('~')
        if q[0]=='PAD': E.append((q[8],(float(q[2])-ox)*.254,(float(q[3])-oy)*.254))
    rot,K=F[ref]; best=[]
    kc={n for n,_,_ in K}; ec={n for n,_,_ in E}
    for t in (0,90,180,270):
        a=math.radians(t); D=[]
        for n,x,y in E:
            X,Y=R(x,y,a); c2=[(X-u,Y-v) for m,u,v in K if m==n]
            if c2: D.append(c2)
        # best translation from first-choice means when unique
        U=[d[0] for d in D if len(d)==1]
        if not U: best.append((99,t,0,0)); continue
        dx=sum(u for u,_ in U)/len(U); dy=sum(v for _,v in U)/len(U)
        best.append((round(max(math.hypot(u-dx,v-dy) for u,v in U),2),t,round(dx,2),round(dy,2)))
    best.sort(); print(ref,c,pk['head']['c_para'].get('package'),'kicad',rot,'best(err,theta,offset)',best[:2],'pads',sorted(ec)[:8],sorted(kc)[:8],'stock',res[c].get('lcsc',{}).get('stock'),res[c].get('updated_at'), '=> jlc',(rot+best[0][1])%360)
print('----')
for c in ('C165948','C12624','C2286','C42411119','C221682','C22461249'):
    r=res[c]; pk=r['packageDetail']['dataStr']; h=pk['head']; ox,oy=float(h['x']),float(h['y'])
    ps=[s.split('~') for s in pk['shape'] if s.startswith('PAD')]
    xs=[(float(q[2])-ox)*.254 for q in ps]; ys=[(float(q[3])-oy)*.254 for q in ps]
    print(c,'pad bbox centre',round((min(xs)+max(xs))/2,2),round((min(ys)+max(ys))/2,2),[(q[8],round(x,2),round(y,2),q[1]) for q,x,y in zip(ps,xs,ys)][:24])
    if c in('C12624','C2286','C42411119'):
        for s in r['dataStr']['shape']:
            if s.startswith('P~'): print('  pin',[t for t in re.split(r'\^\^',s)][0], re.findall(r'~(\w+)~(?:start|end)',s))
        for s in pk['shape']:
            if not s.startswith('PAD') and not s.startswith('SVGNODE'): print('   ',s[:200])
b0={r:v for r,v in F.items() if r in('J1','D1','D2','SW3')}; print(b0)
