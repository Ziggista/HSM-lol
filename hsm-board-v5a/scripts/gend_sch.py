"""Draw the version 5 schematic from design5.py. Symbols come from KiCad 9's libraries and the version 4 schematic.
Usage: python3 tools/gen5_sch.py <v4 schematic> <folder of KiCad libraries> <out.kicad_sch>"""
import sys,re,uuid; sys.path.insert(0,'tools')
from k import parse,kids
import os; from daughter import P,V,G,NAME
v4=open(sys.argv[1]).read(); LIBD=sys.argv[2]; U=lambda:str(uuid.uuid4()); ROOT='5a5e000a-0000-4000-8000-0000000000'+{'TPM32':'d1','W72':'d2','BLANK':'d3','KEYPAD':'d4'}[NAME]+''
def cut(t,name,ind):
    a=t.index(f'{ind}(symbol "{name}"\n'); e=t.index(f'\n{ind})\n',a)+len(ind)+3; return t[a:e]
need=sorted({p[0] for p in P.values()})+['power:+3.3V','power:GND','power:PWR_FLAG']; L=''
for n in need:
    if f'\t\t(symbol "{n}"\n' in v4: L+=cut(v4,n,'\t\t')
    else:
        lib,nm=n.split(':'); b=cut(open(f'{LIBD}/{lib}.kicad_sym').read(),nm,'\t'); assert '(extends' not in b,n
        L+=''.join('\t'+l+'\n' for l in b.replace(f'(symbol "{nm}"\n',f'(symbol "{n}"\n',1).rstrip('\n').split('\n'))
libs={l[1]:l for l in kids(parse('(x '+L+')'),'symbol')}
def pins(l):
    r={}
    for u in kids(libs[l],'symbol'):
        for p in kids(u,'pin'): a=kids(p,'at')[0]; r[kids(p,'number')[0][1]]=(float(a[1]),float(a[2]),float(a[3]))
    return r
out=[]; pw=[0]
def prop(n,v,x,y,h=False): return f'\t\t(property "{n}" "{v}"\n\t\t\t(at {x:.2f} {y:.2f} 0)\n\t\t\t(effects\n\t\t\t\t(font\n\t\t\t\t\t(size 1.27 1.27)\n\t\t\t\t)\n'+('\t\t\t\t(hide yes)\n' if h else '')+'\t\t\t)\n\t\t)\n'
def sym(l,ref,val,fp,x,y,mpn='',lcsc='',bom=True,hide=False,ry=None):
    P_=pins(l); ys=[b for a,b,_ in P_.values()] or [0]; top=max(ys) if len(P_)>4 else 0
    o=f'\t(symbol\n\t\t(lib_id "{l}")\n\t\t(at {x} {y} 0)\n\t\t(unit 1)\n\t\t(exclude_from_sim no)\n\t\t(in_bom {"yes" if bom else "no"})\n\t\t(on_board yes)\n\t\t(dnp no)\n\t\t(uuid "{U()}")\n'
    big=len(P_)>4
    o+=prop('Reference',ref,x if big else x+3.5,y-top-5 if big else y-1.4,hide)+prop('Value',val,x if big else x+(0 if l[:6]=='power:' else 3.5),y-top-2.8 if big else y+({'power:GND':3.8,'power:+3.3V':-3.6}.get(l,1.4)),l=='power:PWR_FLAG')+prop('Footprint',fp,x,y,True)+prop('Datasheet','~',x,y,True)+prop('Description','',x,y,True)
    if mpn: o+=prop('MPN',mpn,x,y,True)
    if lcsc: o+=prop('LCSC',lcsc,x,y,True)
    for n in P_: o+=f'\t\t(pin "{n}"\n\t\t\t(uuid "{U()}")\n\t\t)\n'
    o+=f'\t\t(instances\n\t\t\t(project "{NAME}"\n\t\t\t\t(path "/{ROOT}"\n\t\t\t\t\t(reference "{ref}")\n\t\t\t\t\t(unit 1)\n\t\t\t\t)\n\t\t\t)\n\t\t)\n\t)\n'
    out.append(o); return {n:(round(x+a,2),round(y-b,2),d) for n,(a,b,d) in P_.items()}
def label(n,p,left):
    a=180 if left else 0
    out.append(f'\t(label "{n}"\n\t\t(at {p[0]} {p[1]} {a})\n\t\t(effects\n\t\t\t(font\n\t\t\t\t(size 1.27 1.27)\n\t\t\t)\n\t\t\t(justify {"right" if left else "left"} bottom)\n\t\t)\n\t\t(uuid "{U()}")\n\t)\n')
def wire(a,b): out.append(f'\t(wire\n\t\t(pts\n\t\t\t(xy {a[0]} {a[1]}) (xy {b[0]} {b[1]})\n\t\t)\n\t\t(stroke\n\t\t\t(width 0)\n\t\t\t(type default)\n\t\t)\n\t\t(uuid "{U()}")\n\t)\n')
def nc(p): out.append(f'\t(no_connect\n\t\t(at {p[0]} {p[1]})\n\t\t(uuid "{U()}")\n\t)\n')
def text(t,x,y,s=2): out.append(f'\t(text "{t}"\n\t\t(exclude_from_sim no)\n\t\t(at {x} {y} 0)\n\t\t(effects\n\t\t\t(font\n\t\t\t\t(size {s} {s})\n\t\t\t)\n\t\t\t(justify left)\n\t\t)\n\t\t(uuid "{U()}")\n\t)\n')
def power(n,p): pw[0]+=1; sym('power:+3.3V' if n==V else 'power:GND',f'#PWR{pw[0]:03d}','+3V3' if n==V else 'GND','',p[0],p[1],bom=False,hide=True)
def place(ref,x,y):
    l,val,fp,mpn,lcsc,_,_,_,nets,bom=P[ref]; done.add(ref); q=sym(l,ref,val,fp,x,y,mpn,lcsc,bom); seen=set()
    for n,p in q.items():
        t=nets.get(n); xy=p[:2]
        if t is None:
            if xy not in seen: nc(p)
        elif xy in seen: pass
        elif t in(V,G) and (p[2] in(90,270) or len(q)<=2): power(t,p)
        elif t in(V,G): s=2.54 if p[2]==180 else -2.54; e=(round(p[0]+s,2),p[1]); wire(p,e); power(t,e)
        elif p[2] in(90,270) and len(q)>2: e=(p[0],round(p[1]+(2.54 if p[2]==90 else -2.54),2)); wire(p,e); label(t,e,False)
        else: label(t,p,p[2]==0 and len(q)>2)
        seen.add(xy)
done=set(); g=lambda k:round(k*2.54,2)
def row(refs,x,y,dx=7): [place(r,g(x+i*dx),g(y)) for i,r in enumerate(refs)]
text('Large daughter board: '+NAME,g(4),g(5),4); text('Unbuilt. Joins J7 on the main board with a 20-way ribbon cable.' if NAME=='KEYPAD' else 'Unbuilt. Plugs into either socket on the main board.',g(4),g(8))
big=[r for r in P if r[0] in 'UJ' and r[:2]!='JP']; small=[r for r in P if r not in big]
x=20
for r in big: place(r,g(x),g(30)); x+=30
for i,r in enumerate(small): place(r,g(8+(i%14)*8),g(58+(i//14)*9))
for i,n in enumerate((V,G)):
    p=(g(110+i*6),g(20)); sym('power:PWR_FLAG',f'#FLG{i+1:02d}','PWR_FLAG','',*p,bom=False,hide=True); power(n,p)
if NAME=='W72':
    for i,n in enumerate(('CORE','SYS')): p=(g(122+i*6),g(20)); sym('power:PWR_FLAG',f'#FLG{i+3:02d}','PWR_FLAG','',*p,bom=False,hide=True); label(n,p,False)
assert done==set(P),set(P)-done
head=f'(kicad_sch\n\t(version 20250114)\n\t(generator "eeschema")\n\t(generator_version "9.0")\n\t(uuid "{ROOT}")\n\t(paper "A2")\n\t(title_block\n\t\t(title "Large daughter board {NAME}")\n\t\t(date "2026-12-31")\n\t\t(rev "5a")\n\t)\n\t(lib_symbols\n{L}\t)\n'
open(sys.argv[3],'w').write(head+''.join(out)+'\t(sheet_instances\n\t\t(path "/"\n\t\t\t(page "1")\n\t\t)\n\t)\n\t(embedded_fonts no)\n)\n')
