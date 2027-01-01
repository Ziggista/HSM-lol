"""Fast-memory wiring for the family 6 ball board: routes the memory on its own first, at 50 ohm width, then adds small loops until the lengths match.
Used by gen6b_pcb.py, before every other wire. All positions in mm, y up. Layer 0 is the front, 1 the back."""
import math,json,subprocess,sys,os
import numpy as np
TW,CL,VD,G=.14,.10,.45,.05          # wire, least gap, hole's copper, grid
GAP=.20                              # gap wanted between memory wires in the open, and inside a loop
CKGAP=.42                            # loops stay this far from the clock: three wire widths, as ST asks
WIN=(54.0,13.8,71.0,35.0)            # the part of the board used
NOVIA={'/M_CLK'}
VIA_LEN=1.35                         # electrical length counted for one hole: front to back of the board
def segpt(p,a,b):
    dx,dy=b[0]-a[0],b[1]-a[1]; L=dx*dx+dy*dy; t=0 if L==0 else max(0,min(1,((p[0]-a[0])*dx+(p[1]-a[1])*dy)/L)); return math.hypot(p[0]-a[0]-t*dx,p[1]-a[1]-t*dy)
def segseg(a,b,c,d):
    o=lambda p,q,r:(q[0]-p[0])*(r[1]-p[1])-(q[1]-p[1])*(r[0]-p[0])
    if o(a,b,c)*o(a,b,d)<0 and o(c,d,a)*o(c,d,b)<0: return 0
    return min(segpt(a,c,d),segpt(b,c,d),segpt(c,a,b),segpt(d,a,b))
def paddist(a,b,p):   # a wire's middle line to a pad's edge
    if p[9]: return segpt(p[8],a,b)-p[9]
    n=max(2,int(math.dist(a,b)/.05)+1); return min(math.hypot(max(p[1]-x,0,x-p[3]),max(p[2]-y,0,y-p[4])) for x,y in((a[0]+(b[0]-a[0])*i/n,a[1]+(b[1]-a[1])*i/n) for i in range(n+1)))
MEMO={}
def route(geo,names,exe,secs=40,seed=1,zone=None,vc=70,rad=None,warm=None,save=None):
    x0,y0,x1,y1=WIN; nx,ny=int(round((x1-x0)/G))+1,int(round((y1-y0)/G))+1; gx,gy=np.meshgrid(x0+np.arange(nx)*G,y0+np.arange(ny)*G); e=1e-6
    pads=[p for p in geo['pads'] if p[3]>x0-1 and p[1]<x1+1 and p[4]>y0-1 and p[2]<y1+1]
    inw=lambda a,b:max(a[0],b[0])>x0-1 and min(a[0],b[0])<x1+1 and max(a[1],b[1])>y0-1 and min(a[1],b[1])<y1+1; gv=[v for v in geo['vias'] if inw(v[1:],v[1:])]; gt=[t for t in geo['tracks'] if inw(t[2],t[3])]
    def masks(n):
        f=np.zeros((ny,nx),bool); k=f.copy(); v=f.copy(); f[0]=f[-1]=f[:,0]=f[:,-1]=k[0]=k[-1]=k[:,0]=k[:,-1]=True
        for p in pads:
            d=np.hypot(gx-p[8][0],gy-p[8][1])-p[9] if p[9] else np.hypot(np.maximum(np.maximum(p[1]-gx,0),gx-p[3]),np.maximum(np.maximum(p[2]-gy,0),gy-p[4]))
            if p[0]!=n:
                m=d<TW/2+CL-e; f|=m; v|=d<VD/2+CL-e
                if p[5]: k|=m
            else: v|=d<VD/2+.05
        for q in gv:
            d=np.hypot(gx-q[1],gy-q[2])-VD/2
            if q[0]!=n: f|=d<TW/2+CL-e; k|=d<TW/2+CL-e
            v|=d<VD/2+(CL if q[0]!=n else .1)-e
        for t in gt:
            if t[0]==n: continue
            dx,dy=t[3][0]-t[2][0],t[3][1]-t[2][1]; L=dx*dx+dy*dy or 1; s=np.clip(((gx-t[2][0])*dx+(gy-t[2][1])*dy)/L,0,1); d=np.hypot(gx-t[2][0]-s*dx,gy-t[2][1]-s*dy)-t[4]/2
            (k if t[1] else f)[:]|=d<TW/2+CL-e; v|=d<VD/2+CL-e
        if n in NOVIA: v[:]=True
        return f,k,v
    links=[]
    for n in names:
        ps=[p for p in geo['pads'] if p[0]==n]; done=[ps[0]] if ps[0][6]=='U1' else [next(p for p in ps if p[6]=='U1')]; rest=[p for p in ps if p is not done[0]]; rest.sort(key=lambda p:(p[6][0]!='U',p[6]))
        for p in rest: a=min(done,key=lambda q:math.dist(q[8],p[8])); links.append((n,a,p)); done.append(p)
    cell=lambda c:(int(round((c[1]-y0)/G)),int(round((c[0]-x0)/G))); out=[f'{nx} {ny} {len(links)} {G} {vc}\n'.encode()]; ids={n:i for i,n in enumerate(names)}; memo={}
    for n,a,p in links:
        if n not in memo: memo[n]=MEMO.get((WIN,n)) or MEMO.setdefault((WIN,n),masks(n))
        f,k,v=memo[n]; f=f.copy(); iy,ix=cell(a[8]); ay,ax=cell(p[8]); f[iy,ix]=f[ay,ax]=0; go=np.zeros_like(f); go[ay,ax]=1
        out.append(f'{ids[n]} {iy*nx+ix}\n'.encode()+b''.join(m.astype(np.uint8).tobytes() for m in(f,k,v,go,np.zeros_like(go))))
    cF=np.full((ny,nx),10,np.uint8); cB=np.full((ny,nx),12,np.uint8)
    r=subprocess.run([exe,str(TW),str(CL),str(VD),'999','60','25','0',str(secs),str(seed)],input=b''.join(out)+cF.tobytes()+cB.tobytes(),capture_output=True,env={**os.environ,**({'ZONE':' '.join(map(str,[round((zone[0]-x0)/G),round((zone[1]-y0)/G),round((zone[2]-x0)/G),round((zone[3]-y0)/G),zone[4]]))} if zone else {}),**({'ZRAD':','.join(f'{rad.get(n,zone[4]):.3f}' for n in names)} if rad else {}),**({'WARM':warm} if warm else {})})
    if save: open(save,'wb').write(r.stdout)
    bad=int(r.stderr.decode().split()[-1]); N=nx*ny; res=[]
    for (n,a,p),l in zip(links,r.stdout.decode().split('\n')):
        c=[int(z) for z in l.split()[1:]]; pt=lambda z:(round(x0+(z%N)%nx*G,3),round(y0+(z%N)//nx*G,3)); segs=[]; vs=[]; i=0
        while i<len(c)-1:
            A,B=c[i],c[i+1]
            if A//N!=B//N: vs.append(pt(A)); i+=1; continue
            j=i+1; d=B-A
            while j<len(c)-1 and c[j+1]-c[j]==d: j+=1
            segs.append([A//N,pt(A),pt(c[j])]); i=j
        res.append([n,a[6]+'.'+a[7],p[6]+'.'+p[7],segs,vs])
    return bad,res
length=lambda r:sum(math.dist(s[1],s[2]) for s in r[3])+VIA_LEN*len(r[4])
LOW=['/M_DQS0']+[f'/M_D{i}' for i in range(8)]; HIGH=['/M_DQS1']+[f'/M_D{i}' for i in range(8,16)]   # each half of the data wires is matched to its own strobe
def tune(geo,res,groups=(LOW,HIGH),tol=.3,area=(55.5,14.5,69.5,33),far='U13',secs=60,order=0,cap=2.4):
    """Lengthen the short wires with flat-topped loops where there is room."""
    import time,random; T0=time.time(); rng=random.Random(order); g=.025; ax,ay=area[0],area[1]; nx,ny=int((area[2]-ax)/g)+1,int((area[3]-ay)/g)+1; gx,gy=np.meshgrid(ax+np.arange(nx)*g,ay+np.arange(ny)*g)
    main=[r for r in res if r[2].split('.')[0]==far and any(r[0] in q for q in groups)]; target={n:max(length(r) for r in main if r[0] in q) for q in groups for n in q}
    def paint(m,a,b,r):   # block every point closer than r to the line a-b
        x0,x1=sorted((a[0],b[0])); y0,y1=sorted((a[1],b[1])); w=(slice(max(0,int((y0-r-ay)/g)),max(0,int((y1+r-ay)/g)+2)),slice(max(0,int((x0-r-ax)/g)),max(0,int((x1+r-ax)/g)+2))); X,Y=gx[w],gy[w]
        if not X.size: return
        dx,dy=b[0]-a[0],b[1]-a[1]; L=dx*dx+dy*dy or 1; t=np.clip(((X-a[0])*dx+(Y-a[1])*dy)/L,0,1); m[w]|=(X-a[0]-t*dx)**2+(Y-a[1]-t*dy)**2<(r-1e-6)**2
    def rect(m,p,r):
        w=(slice(max(0,int((p[2]-r-ay)/g)),max(0,int((p[4]+r-ay)/g)+2)),slice(max(0,int((p[1]-r-ax)/g)),max(0,int((p[3]+r-ax)/g)+2))); X,Y=gx[w],gy[w]
        if X.size: m[w]|=np.hypot(np.maximum(np.maximum(p[1]-X,0),X-p[3]),np.maximum(np.maximum(p[2]-Y,0),Y-p[4]))<r
    base=[]
    for l in(0,1):
        m=np.zeros((ny,nx),bool)
        for p in geo['pads']:
            if l==0 or p[5]: paint(m,p[8],p[8],p[9]+TW/2+.12) if p[9] else rect(m,p,TW/2+.12)
        for v in geo['vias']: paint(m,v[1:],v[1:],VD/2+TW/2+.11)
        for t in geo['tracks']:
            if t[1]==l: paint(m,t[2],t[3],TW/2+t[4]/2+.12)
        base.append(m)
    def masks(r,gap):
        o_=[m.copy() for m in base]
        for o in res:
            for l in(0,1):
                for v in o[4]: paint(o_[l],v,v,VD/2+TW/2+(.12 if o is not r else .15))
            if o is not r:
                for s in o[3]: paint(o_[s[0]],s[1],s[2],TW+(max(gap,CKGAP) if o[0]=='/M_CLK' else gap))
        return o_
    def clear(m,pts):
        for a,b in zip(pts,pts[1:]):
            n=int(math.dist(a,b)/.04)+1; t=np.arange(n+1)/n; X=np.rint((a[0]+(b[0]-a[0])*t-ax)/g).astype(int); Y=np.rint((a[1]+(b[1]-a[1])*t-ay)/g).astype(int)
            if X.min()<0 or Y.min()<0 or X.max()>=nx or Y.max()>=ny or m[Y,X].any(): return False
        return True
    def own(r,l,pts,host):
        for s in r[3]:
            if s is host or s[0]!=l: continue
            for i,(a,b) in enumerate(zip(pts,pts[1:])):
                if (i in(0,len(pts)-2)) and (s[1] in(host[1],host[2]) or s[2] in(host[1],host[2])) and math.dist(s[1],s[2])<.3: continue
                if segseg(a,b,s[1],s[2])<TW+GAP-1e-6: return False
        return True
    C=.1; cut=2*C*(2-math.sqrt(2))     # corners cut at 45 degrees shorten each loop a little
    for gap in(GAP,.15,.11):
        stuck=set()
        while time.time()-T0<secs:
            todo=[r for r in main if target[r[0]]-length(r)>tol and r[0] not in stuck]
            if not todo: break
            r=max(todo,key=lambda r:target[r[0]]-length(r)) if order==0 else min(todo,key=lambda r:target[r[0]]-length(r)) if order==1 else rng.choice(todo); need=target[r[0]]-length(r); best=None; M=masks(r,gap); hm=min(cap,(need+cut)/2)
            for s in r[3]:
                L=math.dist(s[1],s[2])
                if L<.5: continue
                u=((s[2][0]-s[1][0])/L,(s[2][1]-s[1][1])/L); m=M[s[0]]
                for w in(.35,.45,.6):
                    for t in np.arange(.06,L-w-.05,.05):
                        for sg in(1,-1):
                            q=(-u[1]*sg,u[0]*sg)
                            P=lambda d,h:(round(s[1][0]+u[0]*d+q[0]*h,4),round(s[1][1]+u[1]*d+q[1]*h,4))
                            mk=lambda h:[P(t,0),P(t,h-C),P(t+C,h),P(t+w-C,h),P(t+w,h-C),P(t+w,0)]
                            lo=best[0] if best else .24
                            if hm<=lo+.02 or not clear(m,mk(lo+.03)) or not own(r,s[0],mk(lo+.03),s): continue
                            h=lo+.03
                            while h+.05<=hm and clear(m,mk(h+.05)) and own(r,s[0],mk(h+.05),s): h+=.05
                            if hm-h<.05 and clear(m,mk(hm)) and own(r,s[0],mk(hm),s): h=hm
                            best=(h,s,mk(h))
            if not best: stuck.add(r[0]); continue
            h,s,pts=best; i=next(i for i,z in enumerate(r[3]) if z is s); r[3][i:i+1]=[[s[0],s[1],pts[0]]]+[[s[0],a,b] for a,b in zip(pts,pts[1:])]+[[s[0],pts[-1],s[2]]]
    return target
def draw(geo,res,fn,k=70,win=(55,13.5,70,33)):
    from PIL import Image,ImageDraw
    im=Image.new('RGB',(int((win[2]-win[0])*k),int((win[3]-win[1])*k)),'white'); d=ImageDraw.Draw(im); X=lambda p:((p[0]-win[0])*k,(win[3]-p[1])*k)
    for l,c in((1,(120,150,230)),(0,(210,60,60))):
        for t in geo['tracks']:
            if t[1]==l: d.line([X(t[2]),X(t[3])],fill=(190,190,190),width=int(t[4]*k))
        for r in res:
            for s in r[3]:
                if s[0]==l: d.line([X(s[1]),X(s[2])],fill=c,width=int(TW*k))
    for p in geo['pads']: a=X((p[1],p[4])); b=X((p[3],p[2])); (d.ellipse if p[9] else d.rectangle)([a,b],outline='black'); d.text((a[0]+3,a[1]+8),p[0][:3]=='/M_' and p[0][3:] or p[0][:4],fill='black')
    for v in geo['vias']: a=X((v[1]-.22,v[2]+.22)); b=X((v[1]+.22,v[2]-.22)); d.ellipse([a,b],outline=(0,130,0),width=3)
    for r in res:
        for v in r[4]: a=X((v[0]-.22,v[1]+.22)); b=X((v[0]+.22,v[1]-.22)); d.ellipse([a,b],outline=(150,0,150),width=4)
    im.save(fn)
if __name__=='__main__':
    geo=json.load(open('out/geom.json')); names=sorted({p[0] for p in geo['pads'] if p[0][:3]=='/M_'},key=lambda n:(n!='/M_CLK',n[:5]!='/M_DQ',n)); sd=int(sys.argv[1]); vc=float(sys.argv[3])
    bad,res=route(geo,names,'./pathfind',secs=int(sys.argv[2]),seed=sd,vc=vc,zone=(57,21.8,69,27.4,float(sys.argv[4]))); print('seed',sd,'conflicts',bad,'holes',sum(len(r[4]) for r in res)); 
    L0={r[0]:round(length(r),1) for r in res if r[2][:3]=='U13'}; print(L0)
    json.dump([bad,res],open(f'out/mem{sd}.json','w')); draw(geo,res,f'out/mem{sd}.png')
