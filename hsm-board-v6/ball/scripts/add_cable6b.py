"""Gives the ball board the 100-leg board's cable connector, J12, for the same key board and the same 101 mm cable.
Ran once, on 2 January 2027, after factory_fixes6.py, from the repository's top folder with KiCad 9's own Python:
  python hsm-board-v6/ball/scripts/add_cable6b.py <KiCad's Connector_FFC-FPC.pretty>
The connector, its wiring and the board's outline match the 100-leg board's: 5 mm longer at the bottom. The pin row J7 stays, as empty holes with the same signals.
The ball board's ROW2 wire ran under that pin row, so it gets a new path."""
import sys,pathlib,heapq,math,pcbnew
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[2]/'scripts'))
from add_cable6 import schematic,board,line,via,text,fill,V,mm,MM
def route(b,net,a,z,box,w=.127,gap=.15,step=.1):
    """Shortest path on a grid from a (on the back) to pin z (through both layers). One side change costs 2 mm."""
    code=net.GetNetCode(); L=(pcbnew.F_Cu,pcbnew.B_Cu); x0,y0,x1,y1=box; nx,ny=round((x1-x0)/step)+1,round((y1-y0)/step)+1
    S=[(l,t.GetEffectiveShape(l)) for t in [*b.GetTracks(),*(q for f in b.GetFootprints() for q in f.Pads())] if t.GetNetCode()!=code or not t.IsOnCopperLayer() for l in L if t.IsOnLayer(l) or t.GetClass()=='PCB_VIA' if t.GetBoundingBox().Intersects(pcbnew.BOX2I(V(x0-1,y0-1),V(x1-x0+2,y1-y0+2)))]
    P=lambda i,j:V(x0+i*step,y0+j*step)
    def free(r):
        g=[[[True]*ny for _ in range(nx)] for _ in L]
        for l,s in S:
            bb=s.BBox(); c=MM(r); k=L.index(l)
            for i in range(max(0,int((mm(bb.GetLeft())-r-x0)/step)),min(nx,int((mm(bb.GetRight())+r-x0)/step)+2)):
                for j in range(max(0,int((mm(bb.GetTop())-r-y0)/step)),min(ny,int((mm(bb.GetBottom())+r-y0)/step)+2)):
                    if g[k][i][j] and s.Collide(P(i,j),c): g[k][i][j]=False
        return g
    T=free(w/2+gap); U=free(.25+gap); at=lambda q:(round((q[0]-x0)/step),round((q[1]-y0)/step)); s=(1,*at(a)); e=at(z); D={s:0}; Q=[(0,s)]; B={}
    while Q:
        d,n=heapq.heappop(Q)
        if d>D[n]: continue
        k,i,j=n
        if (i,j)==e: break
        for di in(-1,0,1):
            for dj in(-1,0,1):
                m=(k,i+di,j+dj)
                if (di or dj) and 0<=m[1]<nx and 0<=m[2]<ny and T[k][m[1]][m[2]]:
                    c=d+step*math.hypot(di,dj)+(.02 if n in B and (i-B[n][1],j-B[n][2])!=(di,dj) else 0)
                    if c<D.get(m,1e9): D[m]=c; B[m]=n; heapq.heappush(Q,(c,m))
        m=(1-k,i,j)
        if U[0][i][j] and U[1][i][j] and d+2<D.get(m,1e9): D[m]=d+2; B[m]=n; heapq.heappush(Q,(d+2,m))
    else: raise SystemExit('no path')
    way=[n]
    while n in B: n=B[n]; way.append(n)
    way.reverse(); run=[way[0]]
    for q,r in zip(way,way[1:]+[None]):
        turn=r is None or r[0]!=q[0] or (q!=way[0] and q[0]==prev[0] and (r[1]-q[1],r[2]-q[2])!=(q[1]-prev[1],q[2]-prev[2]))
        if turn and q!=run[-1]: line(b,net,L[q[0]],[(x0+step*run[-1][1],y0+step*run[-1][2]),(x0+step*q[1],y0+step*q[2])],w); run.append(q)
        if r and r[0]!=q[0]: via(b,net,x0+step*q[1],y0+step*q[2],.5,.2); run.append(r)
        prev=q
    line(b,net,L[way[-1][0]],[(x0+step*e[0],y0+step*e[1]),z],w); print('ROW2 moved',round(d,1),'mm')
p='hsm-board-v6/ball/kicad/HSM6B'; u=schematic(p+'.kicad_sch','J7','J12',415.29,-50.8,'KEY CABLE',True)
b,_=board(p+'.kicad_pcb',sys.argv[1],'J7','J12',85.7,110.4,u,'KEY CABLE',True,.66,.5,[(72.8,108.8),(77.2,108.8),(81.6,108.8),(86.8,108.8)]); G=b.FindNet('GND')
# ROW2 used to reach the pin row from below, where the cable's wires now run
R=b.FindNet('/ROW2')
for t in list(b.GetTracks()):
    q=[round(mm(v),2) for v in(*t.GetStart(),*t.GetEnd())]
    if t.GetNetname()=='/ROW2' and t.Type()==pcbnew.PCB_TRACE_T and abs(mm(t.GetWidth())-.1)<.001 and max(q[1],q[3])>104: b.Delete(t)
route(b,R,(78.3,104),(66.78,107.4),(64,98,82,109.5))
line(b,G,pcbnew.F_Cu,[(88.45,112.7),(89.9,112.7)]); via(b,G,89.9,112.7,.5,.3)
for d in b.GetDrawings():
    if d.GetLayer()!=pcbnew.Edge_Cuts: continue
    if d.GetShape()==pcbnew.SHAPE_T_ARC:
        if mm(d.GetStart().y)>100: d.Move(V(0,5))
    else:
        for get,put in((d.GetStart,d.SetStart),(d.GetEnd,d.SetEnd)):
            q=get()
            if mm(q.y)>100: put(pcbnew.VECTOR2I(q.x,q.y+MM(5)))
for z in b.Zones():
    if z.GetNetname() in('GND','+3V3'):
        o=z.Outline()
        for i in range(o.TotalVertices()):
            q=o.CVertex(i)
            if abs(mm(q.y)-109.6)<.01: o.SetVertex(i,pcbnew.VECTOR2I(q.x,MM(114.6)))
for x in(42,50,58,66,74,95,103,111,119,127): via(b,G,x,113.4,.5,.3)
text(b,'KEY CABLE, CONTACTS DOWN',62,112,1,.15); fill(p+'.kicad_pcb',b)
