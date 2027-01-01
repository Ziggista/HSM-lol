"""Board family 6, ball version, rev A: the same board as design6.py around the 225-ball STM32H7S3L8H6H.
Every signal keeps its port pin from the 100-leg board, except the 64 MB flash, which moves to the chip's second fast port.
Ball map: KiCad 9's symbol STM32H7S3L8HxH, compared by check6b.py with the ball drawing in ST's data sheet DS14359 rev 7, figure 17."""
import re,design6 as s6
from design6 import P,V,G,part,r,c,mv,tp,d,W,H,ISLAND,HOLES
from k import parse,kids
V18='1V8'; MX,MY=61.0,34.5
def port(lib,name):
    t=parse(open(f'lib/{lib}.kicad_sym').read()); q=next(z for z in kids(t,'symbol') if z[1]==name); o=[]
    for u in kids(q,'symbol'):
        for p in kids(u,'pin'): o.append((kids(p,'number')[0][1],kids(p,'name')[0][1],[a[1] for a in kids(p,'alternate')]))
    return o
LQ,BG=port('MCU_ST_STM32H7','STM32H7S3V8Tx'),port('MCU_ST_STM32H7','STM32H7S3L8HxH'); short=lambda n:n.split('-')[0]
io=lambda n:re.match(r'P[A-Z]\d',n)
old={short(n):s6.MCU.get(int(k)) for k,n,_ in LQ if io(n)}
for k in('PA4','PA5','PA6','PA7'): assert old[k][:2]=='F_'; old[k]=None     # the flash leaves SPI1, so these four are free
X={'CLK':'M_CLK','NCS1':'M_CS','DQS0':'M_DQS0','DQS1':'M_DQS1',**{f'IO{i}':f'M_D{i}' for i in range(16)}}
X2={'CLK':'F_SCK','NCS1':'F_CS','IO0':'F_MOSI','IO1':'F_MISO','IO2':'F_IO2','IO3':'F_IO3'}
SUP={'VSS':G,'VSSA':G,'VSSSMPS':G,'VSSUSB':G,'VREFM':G,'VDD':V,'VDDA':V,'VREFP':V,'VDDSMPS':V,'VDD33USB':V,'VDD50USB':V,'VDDXSPI1':V18,'VDDXSPI2':V,
 'VDDLDO':'VCORE','DVDD':'VCORE','VCAP1':'VCORE','VCAP2':'VCORE','VCAP3':'VCORE','VCAP4':'VCORE','VFBSMPS':'VCORE','VLXSMPS':'SW12','VBAT':'VBAT','NRST':'NRST','BOOT0':'BOOT0'}   # the chip's own switching regulator feeds the core, so the linear one's inputs join the core supply (AN5935, 3.5)
MCU={}; FREE=[]
for ball,n,alt in BG:
    if io(n):
        x=[a.split('_',2)[1:] for a in alt if a.startswith('XSPIM')]; net=old.get(short(n))
        if x: net=(X if x[0][0]=='P1' else X2).get(x[0][1])
    else: net=SUP[n]
    if net: MCU[ball]=net
    else: FREE.append(short(n))
assert len(MCU)+len(FREE)==225
kept={n for k,n in s6.MCU.items() if n and n[:2]!='M_'}; assert kept<=set(MCU.values()),kept-set(MCU.values())
for k in'C1 C2 C3 C4 C5 C7 C8 C11 C12 C13 C16 C17 C18 C19 C32 C33 C34 C35 C36 C37 C38 C39 C40 C41 R66 R67 R68 U13'.split(): del P[k]
part('U1','MCU_ST_STM32H7:STM32H7S3L8HxH','STM32H7S3L8H6H','Package_BGA:ST_TFBGA-225_13x13mm_Layout15x15_P0.8mm','STM32H7S3L8H6H','C26441962',MX,MY,0,MCU)
# 32 MB memory, 16 lines, 1.8 V. It has no reset ball: the loader must send the reset command first
PX,PY=63.0,20.1
part('U13','HSM6B:APS256XXN-OB9-BG','APS256XXN-OB9-BG','Package_BGA:BGA-24_6x8mm_Layout5x5_P1.0mm','APS256XXN-OB9-BG','',PX,PY,180,
 {**{b:f'M_D{i}' for i,b in enumerate('D3 D2 C4 D4 D5 E3 E2 E1 C2 B1 A2 A4 A5 B4 B5 C5'.split())},'C3':'M_DQS0','B3':'M_DQS1','B2':'M_CLK','A3':'M_CS','D1':V18,'E4':V18,'C1':G,'E5':G})
c('C39','1uF',68.0,21.6,0,V18); c('C40','100nF',68.0,20.5,0,V18); c('C41','100nF',57.9,21.6,180,V18); r('R66','10k',57.9,17.6,180,'M_CS',V18)
# 1.8 V for the memory and its port on the main chip
part('U14','HSM6B:TLV70218DBV','TLV70218DBVR','Package_TO_SOT_SMD:SOT-23-5','TLV70218DBVR','C44435',54.6,20.6,0,{1:V,2:G,3:V,5:V18})
c('C50','1uF',50.9,21.5,180,V); c('C51','4.7uF',54.6,23.3,180,V18); c('C16','1uF',58.0,26.05,90,V18); c('C17','100nF',59.0,26.05,90,V18); c('C18','100nF',67.4,26.05,90,V18); c('C19','100nF',68.4,26.05,90,V18)
# the chip's switching regulator: coil, 220 pF at the switch ball, 4.7 uF in, 2 x 10 uF out (data sheet figure 26, table 29)
part('L2','Device:L','2.2uH','Inductor_SMD:L_Sunlord_SWPA3015S','SWPA3015S2R2MT','C43389',50.3,36.2,180,{1:'SW12',2:'VCORE'})
part('C52','Device:C','220pF','Capacitor_SMD:C_0402_1005Metric','0402B221K500NT','C1530',53.0,38.2,90,{1:'SW12',2:G})
c('C53','4.7uF',52.5,33.9,180,V); c('C54','10uF',46.6,37.0,180,'VCORE'); c('C55','10uF',46.6,35.2,180,'VCORE')
for q,(x,y,a) in zip(('C11','C12','C37'),((51.95,30.25,180),(70.1,39.6,0),(56.0,25.5,90))): c(q,'2.2uF',x,y,a,'VCORE')
# 3.3 V capacitors round the chip
c('C7','1uF',52.5,31.6,180,V); c('C8','100nF',52.5,32.7,180,V); c('C13','100nF',52.5,28.8,180,'NRST')
for q,x,v in(('C36',57.4,'100nF'),('C38',58.4,'100nF'),('C5',59.4,'100nF'),('C33',63.9,'100nF'),('C34',64.9,'1uF'),('C3',65.9,'100nF'),('C4',66.9,'100nF')): c(q,v,float(x),43.0,90,V)
c('C1','10uF',55.0,44.0,90,V); c('C35','100nF',60.4,43.0,90,'VCORE')
for q,y,v in(('C56',37.6,'100nF'),('C57',35.7,'100nF'),('C58',30.0,'1uF'),('C2',28.1,'100nF')): c(q,v,69.0,y,90,V)
# crystals: the slow one stays at the top left, the main one moves down beside its balls
y=P['Y1']; P['Y1']=(*y[:5],47.6,31.4,*y[7:]); mv('C9',44.3,32.2,180); mv('C10',49.0,28.4,0); mv('Y2',48.6,42.2); mv('C47',46.0,42.3); mv('C48',51.2,42.3); mv('C86',45.1,40.0); mv('C6',53.0,42.6,90)
# 64 MB flash on the second fast port, at 3.3 V
for k_ in('U3','U4'): P[k_]=(P[k_][0],'M95P32-IXMNT/E',P[k_][2],'M95P32-IXMNT/E','C5267629',*P[k_][5:])   # 4 MB backup chips: same package, pads, pins and commands as rev C's 1 MB M95P08
u=P['U7']; P['U7']=(*u[:5],73.3,32.9,270,u[8],u[9]); mv('C70',71.4,27.5,0); mv('R70',74.2,27.5,0); mv('D1',74.2,25.3); mv('R41',73.8,24.1); mv('D2',78.0,25.3); mv('R42',77.8,24.1)
mv('R52',79.2,38.0,180); mv('R53',79.2,30.0,180)
