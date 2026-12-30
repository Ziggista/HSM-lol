import re,uuid,sys
sys.path.insert(0,'/tmp/work'); from k import parse,kids
P='/tmp/kc/hsm/RP2354.kicad_sch'; s=open('/tmp/kc/v1/RP2354.kicad_sch').read()
ROOT='75796f0e-c7bb-4022-b2fb-227ab57b0aaa'; U=lambda:str(uuid.uuid4())
def lib(file,name,new,nick):
    t=open(f'/tmp/kc/{file}').read(); a=t.index(f'\t(symbol "{name}"\n'); e=t.index('\n\t)\n',a)+3; b=t[a:e]
    assert 'extends' not in b,name
    b=b.replace(f'(symbol "{name}"\n',f'(symbol "{nick}:{new}"\n',1).replace(f'(symbol "{name}_',f'(symbol "{new}_')
    return '\n'.join('\t'+l for l in b.split('\n'))+'\n'
L=lib('Memory_EEPROM.kicad_sym','M95256-WMN6P','M95P08-IXMN','HSM')+lib('Power_Protection.kicad_sym','USBLC6-2P6','USBLC6-2SC6','HSM')+lib('Mechanical.kicad_sym','MountingHole','MountingHole','HSM')
L+=lib('Device.kicad_sym','LED','LED','Device')+lib('Device.kicad_sym','Polyfuse','Polyfuse','Device')
i=s.index('(lib_symbols\n')+len('(lib_symbols\n'); s=s[:i]+L+s[i:]
s=s.replace('(paper "A4")','(paper "A3")')
T=parse(s); libs={l[1]:l for l in kids(kids(T,'lib_symbols')[0],'symbol')}
def pins(l):
    r={}
    for u in kids(libs[l],'symbol'):
        for p in kids(u,'pin'): a=kids(p,'at')[0]; r[kids(p,'number')[0][1]]=(float(a[1]),float(a[2]))
    return r
out=[]; paths={}; pw=[200]
def prop(n,v,x,y,h=False): return f'\t\t(property "{n}" "{v}"\n\t\t\t(at {x} {y} 0)\n\t\t\t(effects\n\t\t\t\t(font\n\t\t\t\t\t(size 1.27 1.27)\n\t\t\t\t)\n'+('\t\t\t\t(hide yes)\n' if h else '')+'\t\t\t)\n\t\t)\n'
def sym(l,ref,val,fp,x,y,mpn='',hide=False,bom='yes'):
    u=U(); paths[ref]=u; P_=pins(l)
    o=f'\t(symbol\n\t\t(lib_id "{l}")\n\t\t(at {x} {y} 0)\n\t\t(unit 1)\n\t\t(exclude_from_sim no)\n\t\t(in_bom {bom})\n\t\t(on_board yes)\n\t\t(dnp no)\n\t\t(uuid "{u}")\n'
    big=l.startswith('HSM')
    o+=prop('Reference',ref,x+(0 if big else 3),y-(11 if big else 1.5),hide)+prop('Value',val,x+(0 if big else 3),y+(11 if big else 1.5))+prop('Footprint',fp,x,y,True)+prop('Datasheet','~',x,y,True)+prop('Description','',x,y,True)
    if mpn: o+=prop('MPN',mpn,x,y,True)
    for n in P_: o+=f'\t\t(pin "{n}"\n\t\t\t(uuid "{U()}")\n\t\t)\n'
    o+=f'\t\t(instances\n\t\t\t(project "RP2354"\n\t\t\t\t(path "/{ROOT}"\n\t\t\t\t\t(reference "{ref}")\n\t\t\t\t\t(unit 1)\n\t\t\t\t)\n\t\t\t)\n\t\t)\n\t)\n'
    out.append(o); return {n:(round(x+a,2),round(y-b,2)) for n,(a,b) in P_.items()}
def label(n,p): out.append(f'\t(label "{n}"\n\t\t(at {p[0]} {p[1]} 0)\n\t\t(effects\n\t\t\t(font\n\t\t\t\t(size 1.27 1.27)\n\t\t\t)\n\t\t\t(justify left bottom)\n\t\t)\n\t\t(uuid "{U()}")\n\t)\n')
def power(n,p):
    pw[0]+=1; l,v=('power:+3.3V','+3V3') if n=='3' else ('power:GND','GND')
    sym(l,f'#PWR0{pw[0]}',v,'',p[0],p[1],hide=True)
def text(t,x,y): out.append(f'\t(text "{t}"\n\t\t(exclude_from_sim no)\n\t\t(at {x} {y} 0)\n\t\t(effects\n\t\t\t(font\n\t\t\t\t(size 2 2)\n\t\t\t)\n\t\t\t(justify left)\n\t\t)\n\t\t(uuid "{U()}")\n\t)\n')
def wire(a,b): out.append(f'\t(wire\n\t\t(pts\n\t\t\t(xy {a[0]} {a[1]}) (xy {b[0]} {b[1]})\n\t\t)\n\t\t(stroke\n\t\t\t(width 0)\n\t\t\t(type default)\n\t\t)\n\t\t(uuid "{U()}")\n\t)\n')
SO='Package_SO:SOIC-8_3.9x4.9mm_P1.27mm'; R0='Resistor_SMD:R_0402_1005Metric'; C0='Capacitor_SMD:C_0402_1005Metric'
def chip(ref,y,n,rs,c,title):
    text(title,309.88,y-20.32)
    p=sym('HSM:M95P08-IXMN',ref,'M95P08-IXMNT/E',SO,330.2,y,'M95P08-IXMNT/E')
    ex=dict(zip('1256',n)); ex['3']=ref+'_W'; ex['7']=ref+'_HOLD'
    for k,v in ex.items(): label(v,p[k])
    power('3',p['8']); power('G',p['4'])
    for j,(r,net) in enumerate(zip(rs,(n[0],ref+'_W',ref+'_HOLD'))):
        q=sym('Device:R',r,'10k',R0,360.68+j*15.24,y,'0402WGF1002TCE'); power('3',q['1']); label(net,q['2'])
    q=sym('Device:C',c,'100nF',C0,406.4-2.54*2,y,'CL05B104KA5NNNC'); power('3',q['1']); power('G',q['2'])
chip('U3',50.8,('SPI1_CS','o12','SPI1_MOSI','SPI1_SCK'),('R55','R56','R57'),'C43','Backup copy A (SPI1: GPIO12 to 15)')
chip('U4',101.6,('o5','o4','o7','o6'),('R58','R59','R60'),'C44','Backup copy B (SPI0: GPIO4 to 7)')
text('USB surge protection',309.88,134.62)
p=sym('HSM:USBLC6-2SC6','U5','USBLC6-2SC6','Package_TO_SOT_SMD:SOT-23-6',330.2,152.4,'USBLC6-2SC6')
for k,v in {'1':'USB_DP','6':'USB_DP','3':'USB_DM','4':'USB_DM','5':'VBUS_USB'}.items(): label(v,p[k])
power('G',p['2'])
for j in range(4): sym('HSM:MountingHole',f'H{j+1}','M2','MountingHole:MountingHole_2.2mm_M2',360.68+j*12.7,152.4,bom='no')
text('Fuse, status lights and approve button',309.88,180.34)
q=sym('Device:Polyfuse','F1','500mA','Resistor_SMD:R_0805_2012Metric',330.2,198.12,'SMD0805-050'); label('VBUS_USB',q['1']); label('VBUS',q['2'])
pw[0]+=1; sym('power:PWR_FLAG','#FLG02','PWR_FLAG','',345.44,187.96,hide=True); label('VBUS',(345.44,187.96))
for r,d,v,m,nt,x in(('R61','D1','GREEN','19-217/GHC-YR1S2/3T','LED_G',360.68),('R62','D2','RED','KT-0603R','LED_R',381.0)):
    q=sym('Device:R',r,'1k','Resistor_SMD:R_0402_1005Metric',x,195.58,'0402WGF1001TCE'); label(nt,q['1']); label(nt+'_A',q['2'])
    q=sym('Device:LED',d,v,'LED_SMD:LED_0603_1608Metric',x,213.36,m); label(nt+'_A',q['2']); power('G',q['1'])
q=sym('Switch:SW_Push','SW3','APPROVE','USB-C-Power-tester:SW_Push_1P1T_NO_CK_KMR2',330.2,220.98,'KMR241G LFS'); label('BTN_OK',q['1']); power('G',q['2'])
# free GPIO13-15
def rmnc(s,x,y):
    i=s.index(f'\t(no_connect\n\t\t(at {x} {y})'); return s[:i]+s[s.index('\n\t)\n',i)+4:]
for y,n in((87.63,'SPI1_CS'),(90.17,'SPI1_SCK'),(92.71,'SPI1_MOSI')): s=rmnc(s,87.63,y); label(n,(87.63,y))
s=rmnc(s,87.63,95.25); label('BTN_OK',(87.63,95.25)); s=rmnc(s,30.48,91.44); s=rmnc(s,30.48,88.9)
label('LED_G',(87.63,97.79)); label('LED_R',(87.63,100.33))
def rmsym(s,ref):
    i=s.index(f'"Reference" "{ref}"'); a=s.rfind('\n\t(symbol\n',0,i)+1; return s[:a]+s[s.index('\n\t)\n',i)+4:]
s=rmsym(s,'D1'); s=rmsym(s,'#PWR010')
W=re.compile(r'\t\(wire\n\t\t\(pts\n\t\t\t\(xy ([\d.]+) ([\d.]+)\) \(xy ([\d.]+) ([\d.]+)\)[\s\S]*?\n\t\)\n')
bad={(82.55,88.9,82.55,100.33),(87.63,97.79,85.09,97.79),(87.63,100.33,82.55,100.33),(85.09,97.79,85.09,91.44),(38.1,83.82,38.1,80.01),(45.72,91.44,85.09,91.44),(38.1,80.01,40.64,80.01),(82.55,88.9,45.72,88.9),(191.77,53.34,231.14,53.34)}
cnt=[0]
def wf(m):
    if tuple(map(float,m.groups())) in bad: cnt[0]+=1; return ''
    return m[0]
s=W.sub(wf,s); print('wires removed',cnt[0],len(bad))
i=s.index('\t(label "VBUS"\n\t\t(at 40.64 80.01'); s=s[:i]+s[s.index('\n\t)\n',i)+4:]
wire((191.77,53.34),(198.12,53.34)); label('VBUS_USB',(198.12,53.34)); wire((204.47,53.34),(231.14,53.34))
i=s.index('"Reference" "J1"'); s=s[:i]+s[i:].replace('"Value" "USB_C_Receptacle_USB2.0_14P"','"Value" "TYPE-C-31-M-12"',1)
# shell to ground, new socket
s=s.replace('USB-C-Power-tester:TYPE-C-31-M-14','Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12').replace('TYPE-C-31-M-14','TYPE-C-31-M-12')
power('G',(214.63,100.33))
i=s.index('\n\t(symbol\n')+1; s=s[:i]+''.join(out)+s[i:]
open(P,'w').write(s)
import json; json.dump(paths,open('/tmp/kc/paths.json','w'))
