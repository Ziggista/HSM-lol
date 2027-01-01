"""Looks for a memory layout with balanced lengths, and saves each better one. Then mem6b-join.py adds the flash and writes mem6b-routes.json.
First run gen6b_pcb.py with GEOM=1, which writes out/geom.json. Then: mem6b-search.py <job> <seeds> <gap to the clock, mm>. The stored layout came from seed 4 and 0.42."""
import json,sys,os,copy,random; sys.path.insert(0,'tools'); import mem6b as m
CK=float(sys.argv[3]); m.CKGAP=CK
geo=json.load(open('out/geom.json')); names=sorted({p[0] for p in geo['pads'] if p[0][:3]=='/M_'},key=lambda n:(n!='/M_CLK',n[:5]!='/M_DQ',n))
Ln=lambda res:{r[0]:m.length(r) for r in res if r[2][:3]=='U13'}; top=lambda M:[max(M[n] for n in g) for g in(m.LOW,m.HIGH)]
def score(M): return max(t-min(M[n] for n in g) for g,t in zip((m.LOW,m.HIGH),top(M)))
best=None; rng=random.Random(int(sys.argv[1])); seeds=[int(x) for x in sys.argv[2].split(',')]
for rnd in range(99):
  for sd in seeds:
    vc,z=rng.choice((45,60,60)),rng.choice((.26,.30,.34)); Z=(57,22.2,69,27.6,z); w=f'out/x{sys.argv[1]}'
    bad,R1=m.route(geo,names,'./pathfind',secs=10,seed=sd+1000*rnd,vc=vc,zone=Z,save=w,rad={'/M_CLK':CK+.14})
    if bad: continue
    L=Ln(R1); T=top(L)
    print('#',sd+1000*rnd,T,flush=True)
    if T[0]>17 or T[1]>21: continue
    f=rng.choice((.7,.8,.9)); rad={n:max(z,min(.9,.30+((t-L[n])/6+.12)/2)*f) if t-L[n]>.5 else z for g,t in zip((m.LOW,m.HIGH),T) for n in g}; rad['/M_CLK']=CK+.14
    for it in range(-1,8):
        b2,r2=(0,R1) if it<0 else m.route(geo,names,'./pathfind',secs=6,seed=sd+1000*it+int(sys.argv[1]),vc=vc,zone=Z,rad=rad,warm=w,save=w+'n')
        if b2: rad={n:max(z,v*.9) if n!='/M_CLK' else v for n,v in rad.items()}; continue
        it<0 or os.replace(w+'n',w); t2=top(Ln(r2))
        if t2[0]>17.5 or t2[1]>21.5: break
        q=copy.deepcopy(r2); m.tune(geo,q,secs=6,order=0,cap=rng.choice((2.4,.9))); M=Ln(q); s=score(M)
        for g,t in zip((m.LOW,m.HIGH),top(M)):
            for n in g:
                d=t-M[n]; rad[n]=min(1.1,rad[n]*(1+.12*d)) if d>.5 else max(z,rad[n]*.97)
        if best is None or s<best-.05:
            best=s; print(round(s,1),'seed',sd,vc,z,'it',it,'holes',sum(len(r[4]) for r in q),'top',[round(x,1) for x in top(M)],'clk',round(M['/M_CLK'],1),'cs',round(M['/M_CS'],1),{n[3:]:round(M[n],1) for g,t in zip((m.LOW,m.HIGH),top(M)) for n in g if t-M[n]>.7},flush=True); json.dump(q,open(f'out/ck{sys.argv[1]}.json','w'))
        if s<.8: sys.exit()
