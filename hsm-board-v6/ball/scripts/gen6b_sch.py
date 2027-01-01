"""Draw the family 6 schematic from design6.py. Symbols come from KiCad 9's libraries, HSM6.kicad_sym and the version 4 schematic.
Usage: python3 tools/gen6_sch.py <v4 schematic> <folder of KiCad libraries> <out.kicad_sch>"""
import sys,re,uuid; sys.path.insert(0,'tools')
from k import parse,kids
import design5c
from design6b import P,V,G
v4=open(sys.argv[1]).read(); LIBD=sys.argv[2]; U=lambda:str(uuid.uuid4()); ROOT='60000000-0000-4000-8000-000000000006'
def cut(t,name,ind):
    a=t.index(f'{ind}(symbol "{name}"\n'); e=t.index(f'\n{ind})\n',a)+len(ind)+3; return t[a:e]
need=sorted({p[0] for p in P.values()})+['power:+3.3V','power:GND','power:PWR_FLAG']; L=''
for n in need:
    if f'\t\t(symbol "{n}"\n' in v4: L+=cut(v4,n,'\t\t')
    else:
        lib,nm=n.split(':'); b=cut(open(f'{LIBD}/{lib}.kicad_sym').read(),nm,'\t'); assert '(extends' not in b,n
        L+=''.join('\t'+l+'\n' for l in b.replace(f'(symbol "{nm}"\n',f'(symbol "{n}"\n',1).rstrip('\n').split('\n'))
L=re.sub(r'\(pin power_out line(?=(?:(?!\(pin ).)*?"VCAP\d")',r'(pin passive line',L,flags=re.S)   # the three VCAP pins are one supply, joined on the board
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
    o+=f'\t\t(instances\n\t\t\t(project "HSM6B"\n\t\t\t\t(path "/{ROOT}"\n\t\t\t\t\t(reference "{ref}")\n\t\t\t\t\t(unit 1)\n\t\t\t\t)\n\t\t\t)\n\t\t)\n\t)\n'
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
text('DIY HSM board family 6: ball version, STM32H7S3L8H6H with 32 MB of outside memory'.replace('"',"'"),g(4),g(5),4); text('Unbuilt. Pin map and notes are in README.md.',g(4),g(8))
text('Main chip. Its own 64 KB flash holds only the loader',g(180),g(14)); place('U1',g(200),g(62))
text('Chip supplies, 3.3 V',g(4),g(66)); row(['C1','C2','C3','C4','C5','C8','C36','C38','C7','C56','C57','C58'],5,71,4.5); row(['C16','C17','C18','C19','C53','C33','C34','C6','C86'],5,76,6)
text('Core supply, from the chip\'s own switching regulator',g(4),g(81)); row(['L2','C52','C54','C55','C11','C12','C37','C35'],5,85,3.6); text('24 MHz crystal, for USB',g(32),g(81)); row(['Y1','C9','C10'],34,85); text('Reset',g(52),g(81)); row(['C13'],54,85)
text('Loader button: hold while plugging in the SERIAL port, not the PC port',g(4),g(92)); row(['SW1','R10'],8,97,9); text('Debug holes',g(32),g(92)); place('J2',g(34),g(98))
text('USB-C, surge protection, 3.3 V 2 A switching regulator',g(60),g(8)); place('J1',g(68),g(22)); row(['R52','R53'],82,16); place('U5',g(100),g(18)); place('F1',g(116),g(18)); place('U2',g(130),g(17)); row(['L1','C42','R61','R62','C14','C15'],140,18,5)
for i,(u,k,s) in enumerate((('U3','A','SPI2'),('U4','B','SPI3'))): text(f'Backup copy {k}, {s}',g(60),g(40+i*17)); place(u,g(70),g(47+i*17)); row({'U3':['R55','R56','R57','C43'],'U4':['R58','R59','R60','C44']}[u],84,47+i*17)
text('SE052F secure chip, I2C2. Reset is open-drain: never drive it high',g(60),g(74)); place('U6',g(70),g(84)); row(['R63','R64','R65','C45','C46'],84,84)
text('Main storage: 64 MB flash, second fast port',g(60),g(95)); place('U7',g(70),g(103)); row(['R70','C70'],86,103)
text('Keys, on their own board. 3 columns, split by diodes, and 4 rows. APPROVE has a pin of its own',g(4),g(108)); row(['D5','D6','D7'],8,113,9)
place('J7',g(14),g(124))
text('Switches: 1-4 key board, 5 zeroise arm,',g(4),g(164)); text('6 W72 power, 7 spare, 8 lock backups',g(4),g(166)); place('SW4',g(14),g(178)); text('Links in place of SW4 on a production board. Fit R121-R124 and R126 only',g(4),g(194)); row([f'R{i}' for i in range(121,129)],8,199,7); place('SW2',g(28),g(176)); place('SW3',g(28),g(184))
text('Debug lights on the screen wires, I2C address 0x20, and two power lights',g(40),g(166)); place('U12',g(52),g(182)); row(['C83'],62,176); row([f'D{i}' for i in range(11,19)],68,174,6); row([f'R{i}' for i in range(101,109)],68,184,6); row(['D19','R109','D20','R110'],68,194,6)
text('APPROVE lights: lit while an approval is waiting. Q2 darkens the key board one when switch 4 is off',g(104),g(166)); row(['D21','R114','R117','R115','R116','Q2'],122,174,7)
text('Screen, 3.3 V I2C. JP1 and JP2 swap its first two pins',g(114),g(80)); place('J3',g(118),g(85)); place('JP1',g(128),g(85)); place('JP2',g(140),g(85))
text('One pin for both lights: low green, high red, floating off',g(34),g(108)); row(['D1','R41','D2','R42'],37,113,6)
text('Clock and coin cell. The cell keeps the time and the case switch working while unplugged',g(4),g(145)); place('BT1',g(9),g(151)); row(['R47','D8','D9','Y2','C47','C48'],16,151,9)
text('Serial console on its own USB-C socket. It never powers the box',g(114),g(30)); place('J4',g(122),g(46)); row(['R81','R82'],134,40,6); place('U11',g(150),g(40)); place('U8',g(140),g(56)); row(['R83','R84','C81','C82'],152,54,6)
text('Pull-ups for the screen, I2C1',g(114),g(72)); row(['R71','R72'],122,78,8)
text('Case switch, TAMP_IN1',g(114),g(92)); place('J11',g(118),g(96)); text('Screw holes',g(146),g(88)); row([f'H{i}' for i in range(1,5)],144,93,3)
text('NXP W72 signing chip, SPI5. Switch 6 is off until its supply has been measured. Leave this group off for a box without it',g(60),g(112))
place('U10',g(74),g(126)); place('J8',g(98),g(119)); place('Y3',g(108),g(119)); row(['Q1','R111','C84','R112','JP6'],112,132,6); row([f'R{i}' for i in range(91,96)],98,132,6); row([f'C{i}' for i in range(20,26)],92,139,6); row([f'C{i}' for i in range(26,32)]+['C85'],92,146,6)
text('Holes for a logic analyser',g(114),g(128)); place('J9',g(118),g(134)); place('J10',g(130),g(133)); text('Measuring points',g(130),g(119)); [place(f'TP{i}',g(118+i*4),g(123)) for i in range(3,7)]
for i,n in enumerate(('VBUS','VCORE',G,'VBUS_USB',V,'W72_3V3','VBAT','VBUS_SER','W_CORE','W_SYS','SW12')):
    p=(g(114+i*5),g(106)); sym('power:PWR_FLAG',f'#FLG{i+1:02d}','PWR_FLAG','',*p,bom=False,hide=True); power(n,p) if n in(G,V) else label(n,p,False)
text('Tells KiCad these nets are powered',g(114),g(101))
text('32 MB memory, 16 lines, 1.8 V, and its regulator',g(150),g(150)); place('U13',g(160),g(164)); row(['C39','C40','C41','R66','C50','C51'],174,164,6); place('U14',g(160),g(184))
assert done==set(P),set(P)-done
head=f'(kicad_sch\n\t(version 20250114)\n\t(generator "eeschema")\n\t(generator_version "9.0")\n\t(uuid "{ROOT}")\n\t(paper "A1")\n\t(title_block\n\t\t(title "DIY HSM board family 6, ball version")\n\t\t(date "2026-12-31")\n\t\t(rev "6b-a")\n\t)\n\t(lib_symbols\n{L}\t)\n'
open(sys.argv[3],'w').write(head+''.join(out)+'\t(sheet_instances\n\t\t(path "/"\n\t\t\t(page "1")\n\t\t)\n\t)\n\t(embedded_fonts no)\n)\n')
