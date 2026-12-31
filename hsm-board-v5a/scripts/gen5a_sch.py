"""Draw the version 5 schematic from design5.py. Symbols come from KiCad 9's libraries and the version 4 schematic.
Usage: python3 tools/gen5_sch.py <v4 schematic> <folder of KiCad libraries> <out.kicad_sch>"""
import sys,re,uuid; sys.path.insert(0,'tools')
from k import parse,kids
from design5a import P,V,G
v4=open(sys.argv[1]).read(); LIBD=sys.argv[2]; U=lambda:str(uuid.uuid4()); ROOT='5a5e000a-0000-4000-8000-00000000005a'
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
    o+=f'\t\t(instances\n\t\t\t(project "HSM5a"\n\t\t\t\t(path "/{ROOT}"\n\t\t\t\t\t(reference "{ref}")\n\t\t\t\t\t(unit 1)\n\t\t\t\t)\n\t\t\t)\n\t\t)\n\t)\n'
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
text('DIY HSM version 5a "Large": STM32U5A5RJT6Q'.replace('"',"'"),g(4),g(5),4); text('Unbuilt. Pin map and notes are in README.md.',g(4),g(8))
text('Main chip. Keys and backup copy C live in its own flash',g(4),g(14)); place('U1',g(24),g(40))
text('Chip supplies, 3.3 V',g(4),g(66)); row(['C1','C2','C3','C4','C5','C6','C7','C8','C15'],5,71,6)
text('Core supply: VLXSMPS, L1, VDD11',g(4),g(79)); row(['L1','C11','C12'],5,84); text('16 MHz crystal, for USB',g(32),g(79)); row(['Y1','C9','C10'],34,84); text('Reset',g(52),g(79)); row(['C13'],54,84)
text('Loader button: hold while plugging in USB',g(4),g(92)); row(['SW1','R10'],8,97,9); text('Debug holes',g(32),g(92)); place('J2',g(34),g(98))
text('USB-C, surge protection, 3.3 V regulator',g(60),g(8)); place('J1',g(68),g(22)); row(['R52','R53'],82,16); place('U5',g(100),g(18)); place('F1',g(116),g(18)); place('U2',g(130),g(17)); row(['C42','C14'],142,18)
for i,(u,k,s) in enumerate((('U3','A','SPI2'),('U4','B','SPI3'))): text(f'Backup copy {k}, {s}',g(60),g(40+i*17)); place(u,g(70),g(47+i*17)); row({'U3':['R55','R56','R57','C43'],'U4':['R58','R59','R60','C44']}[u],84,47+i*17)
text('SE052F secure chip, I2C2. Reset is open-drain: never drive it high',g(60),g(74)); place('U6',g(70),g(84)); row(['R63','R64','R65','C45','C46'],84,84)
text('Main storage: 64 MB flash, OCTOSPI port 1',g(60),g(95)); place('U7',g(70),g(103)); row(['R70','C70'],86,103)
text('Keypad and APPROVE',g(4),g(108))
for i in range(12): place(f'SW{11+i}',g(8+(i%6)*9),g(113+(i//6)*7))
place('SW3',g(8),g(127)); text('One pin for both lights: low green, high red, floating off',g(18),g(122)); row(['R61','D1','R62','D2'],20,127)
text('Clock and coin cell. The cell keeps the time and the case switch working while unplugged',g(4),g(137)); place('BT1',g(9),g(143)); row(['R47','D4','Y2','C47','C48'],16,143,9)
text('RS-232 console, Cisco pin order',g(114),g(30)); place('U8',g(124),g(46)); row(['C81','C82','C83','C84','C85'],138,40,5); place('D3',g(142),g(50)); place('J3',g(152),g(62))
text('Plug-in OLED, I2C1. Cut and re-bridge JP1 and JP2 if the module has VCC first',g(114),g(72)); place('J4',g(122),g(78)); place('JP1',g(132),g(78)); place('JP2',g(142),g(78)); row(['R71','R72','C71'],150,78,5)
text('Case switch, TAMP_IN1',g(114),g(88)); place('TP1',g(118),g(93)); place('TP2',g(134),g(93)); text('Screw holes',g(146),g(88)); row(['H1','H2','H3','H4'],147,93,4)
text('Daughter board sockets, SPI1. Power is switched, limited to about 0.27 A each. JP3 and JP4 are open: they share the screen bus',g(60),g(112))
for k in (1,2):
    B=80+10*k; y=119+(k-1)*21; text(f'Socket {k}, Pmod pin order',g(60),g(y-4)); place(f'J{4+k}',g(68),g(y)); place(f'U{8+k}',g(84),g(y)); place(f'H{4+k}',g(150),g(y))
    row([f'R{B+i}' for i in range(8)],62,y+8,6); row([f'C{B+i}' for i in range(6,10)],112,y+8,6)
place('R89',g(100),g(119)); place('JP3',g(112),g(119)); place('JP4',g(124),g(119))
for i,n in enumerate(('VBUS','VDD11',G,'VBUS_USB','VLX','S1_3V3','S2_3V3','VBAT')):
    p=(g(118+i*8),g(106)); sym('power:PWR_FLAG',f'#FLG{i+1:02d}','PWR_FLAG','',*p,bom=False,hide=True); power(n,p) if n==G else label(n,p,False)
text('Tells KiCad these nets are powered',g(114),g(101))
assert done==set(P),set(P)-done
head=f'(kicad_sch\n\t(version 20250114)\n\t(generator "eeschema")\n\t(generator_version "9.0")\n\t(uuid "{ROOT}")\n\t(paper "A2")\n\t(title_block\n\t\t(title "DIY HSM version 5a Large")\n\t\t(date "2026-12-31")\n\t\t(rev "5a")\n\t)\n\t(lib_symbols\n{L}\t)\n'
open(sys.argv[3],'w').write(head+''.join(out)+'\t(sheet_instances\n\t\t(path "/"\n\t\t\t(page "1")\n\t\t)\n\t)\n\t(embedded_fonts no)\n)\n')
