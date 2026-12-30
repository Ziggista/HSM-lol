import sys,csv,re,math,glob
from gerbonara import LayerStack,GerberFile,ExcellonFile
D='/tmp/kc/v3/fab/'
st=LayerStack.open(D); print('board mm',[tuple(round(v,3) for v in p) for p in st.board_bounds()] if st.board_bounds() else None)
from gerbonara.utils import MM
def flashes(f):
    g=GerberFile.open(f); o=[]
    for x in g.objects:
        if type(x).__name__=='Flash': o.append((x.unit.convert_to(MM,x.x) if hasattr(x.unit,'convert_to') else x.x, x.unit.convert_to(MM,x.y) if hasattr(x.unit,'convert_to') else x.y))
    return g,o
for f in sorted(glob.glob(D+'*.g*')):
    if f.endswith('gbrjob'): continue
    g,o=flashes(f); print(f.split('-')[-1],'objects',len(g.objects),'flashes',len(o),'min line',min([round(a.diameter,3) for a in g.apertures() if hasattr(a,'diameter')] or [0]) if callable(getattr(g,'apertures',None)) else '')
for f in glob.glob(D+'*.drl'):
    e=ExcellonFile.open(f); print(f.split('-')[-1],'holes',len(e.objects),'sizes',e.drill_sizes() if hasattr(e,'drill_sizes') else '')
# every paste-carrying placement in the CPL has paste flashes near its pads
g,p=flashes(D+'RP2354-F_Paste.gtp')
for r in csv.DictReader(open('/tmp/kc/out3/cpl-jlcpcb.csv')):
    x=float(r['Mid X'][:-2]); y=float(r['Mid Y'][:-2]); n=min(math.hypot(a-x,b-y) for a,b in p)
    if n>5: print('no paste near',r['Designator'],round(n,2))
print('paste flashes',len(p))
