"""Wires the flash beside a memory layout from mem6b-search.py, prints every length, and writes tools/mem6b-routes.json."""
import json,sys; sys.path.insert(0,'tools'); import mem6b as m
geo=json.load(open('out/geom.json')); mem=json.load(open(sys.argv[1]))
for n,a,z,segs,vs in mem: geo['tracks']+=[[n,l,p,q,.14] for l,p,q in segs]; geo['vias']+=[[n,*v] for v in vs]
m.WIN=(60.0,24.0,78.5,40.5); names=sorted({p[0] for p in geo['pads'] if p[0][:3]=='/F_'},key=lambda n:(n!='/F_SCK',n)); m.NOVIA={'/F_SCK'}
bad,res=m.route(geo,names,'./pathfind',secs=25,seed=1,vc=60,zone=(67.5,25,78,40,.38)); print(bad,{r[0]+'>'+r[2]:round(m.length(r),1) for r in res}); M={r[0]:round(m.length(r),2) for r in mem if r[2][:3]=='U13'}; print(M)
if bad==0: json.dump(mem+res,open('tools/mem6b-routes.json','w'))
m.draw(geo,mem,'out/mem-final.png')
