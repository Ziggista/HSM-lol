"""Version 5b "Large", one board: parts, nets and positions. Built from version 5's list, whose main chip, supply, USB and storage block keeps its layout, moved by DX, DY.
Positions are in mm from the lower left corner of a 100 x 100 mm board SEEN FROM THE BACK, y up, because every factory-fitted part is on the back.
For a position seen from the front, take 100 - x. Parts in FRONT are fitted on the front by hand; their angle is as seen from the front."""
import design5 as d5
from design5 import V,G,R0,C0,SO,TP,part,r,c
W,H=100.0,100.0; DX,DY=36.2,60.0; P=d5.P; FRONT=set()
for k in ('J5','Q1','R80','R81','C80','SW1','SW3','SW4','H1','H2','H3','H4','TP1','TP2','D1','D2','R61','R62'): del P[k]
for k,p in list(P.items()): P[k]=(*p[:5],round(p[5]+DX,3),round(p[6]+DY,3),*p[7:])
MCU=dict(d5.MCU)
for n in (9,15,16,17,20,21,22,23,24,25,55): MCU.pop(n)
MCU.update({1:'VBAT',3:'LSE_IN',4:'LSE_OUT',9:'BTN_OK',16:'F_CS',17:'F_SCK',22:'F_IO3',23:'F_IO2',24:'F_IO1',25:'F_IO0',   # 64 MB flash, OCTOSPI port 1
 36:'ROW4',38:'ROW2',39:'ROW3',41:'ROW1',50:'LED',14:'COL1',15:'COL2',61:'COL3', # keypad, lights
 20:'SL1_CS',21:'SL_SCK',56:'SL_MISO',57:'SL_MOSI',55:'SL_IRQ',40:'SL_EN',       # daughter board, SPI1. Pin 26, slot 2's chip select on 5a, is spare
 42:'SER_TX',43:'SER_RX',58:'SCR_SCL',59:'SCR_SDA'})                             # USART1, I2C1
def mv(ref,x,y,rot=None): p=P[ref]; P[ref]=(*p[:5],x,y,p[7] if rot is None else rot,*p[8:])
u=P['U1']; P['U1']=(*u[:8],{str(k):v for k,v in MCU.items()},u[9])
part('SW1','Switch:SW_Push','BOOT','Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A','TS-1187A-B-A-B','C318884',87.05,92.2,0,{1:V,2:'BOOT0'})
P['J2']=(*P['J2'][:8],{k:v for k,v in P['J2'][8].items() if k!='5'},False)
mv('J2',P['J2'][5],96.95); mv('R10',82.55,P['R10'][6])
# 64 MB flash. The IQ version leaves the factory with its four data lines switched on
part('U7','Memory_Flash:W25Q32JVZP','W25Q512JVEIQ','Package_SON:WSON-8-1EP_8x6mm_P1.27mm_EP3.4x4.3mm','W25Q512JVEIQ','C7389628',63.0,71.0,90,{1:'F_CS',2:'F_IO1',3:'F_IO2',4:G,5:'F_IO0',6:'F_SCK',7:'F_IO3',8:V,9:G})
c('C70','100nF',58.1,73.5,90,V); r('R70','10k',58.1,69.9,90,V,'F_CS')
# the two backup chips, between the main chip and the coin cell
for k,q in{'U3':(49.9,83.6,'R55','R56','R57','C43'),'U4':(49.9,94.2,'R58','R59','R60','C44')}.items():
    ax,ay=q[0]-P[k][5],q[1]-P[k][6]
    for n in(k,*q[2:]): mv(n,round(P[n][5]+ax,3),round(P[n][6]+ay,3))
# second USB-C socket: serial console. The CH340C runs from the box's own 3.3 V, so the PC sees the port only while the box is on, and this socket never powers the box
part('J4','Connector:USB_C_Receptacle_USB2.0_14P','TYPE-C-31-M-12','Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12','TYPE-C-31-M-12','C165948',3.8,76.6,270,{'A1':G,'A12':G,'B1':G,'B12':G,'S1':G,'A4':'VBUS_SER','A9':'VBUS_SER','B4':'VBUS_SER','B9':'VBUS_SER','A5':'SER_CC1','B5':'SER_CC2','A6':'SER_DP','B6':'SER_DP','A7':'SER_DM','B7':'SER_DM'})
part('U11','HSM:USBLC6-2SC6','USBLC6-2SC6','Package_TO_SOT_SMD:SOT-23-6','USBLC6-2SC6','C7519',12.4,75.6,0,{1:'SER_DP',2:G,3:'SER_DM',4:'SER_DM',5:'VBUS_SER',6:'SER_DP'})
r('R81','5.1k',11.0,72.0,0,'SER_CC1',G); r('R82','5.1k',11.0,79.3,0,'SER_CC2',G)
part('U8','HSM5A:CH340C','CH340C','Package_SO:SOIC-16_3.9x9.9mm_P1.27mm','CH340C','C84681',22.4,72.9,90,{1:G,2:'CH_TX',3:'CH_RX',4:V,5:'SER_DP',6:'SER_DM',16:V})
r('R83','1k',29.6,69.6,90,'CH_TX','SER_RX'); r('R84','1k',30.8,69.6,90,'SER_TX','CH_RX'); c('C81','100nF',16.2,77.6,90,V); c('C82','100nF',22.0,68.2,0,V)
# clock and coin cell. D4 feeds the chip's battery pin from 3.3 V or the cell, whichever is higher, and never charges the cell. R47 limits the current if D4 fails
c6=P['C6']; P['C6']=(*c6[:8],{'1':'VBAT','2':G},c6[9])
part('BT1','Device:Battery_Cell','CR2032','Battery:BatteryHolder_Keystone_3034_1x20mm','','',32.1,88.9,0,{1:'BATT',2:G},False)
part('D4','Device:D_Schottky_Dual_CommonCathode_AAK','BAT54C','Package_TO_SOT_SMD:SOT-23','BAT54C','C22466350',57.2,91.6,0,{1:V,2:'BATT_R',3:'VBAT'}); r('R47','1k',57.2,89.2,0,'BATT','BATT_R')
part('Y2','Device:Crystal','32.768kHz','Crystal:Crystal_SMD_3215-2Pin_3.2x1.5mm','Q13FC13500004','C32346',62.4,92.2,0,{1:'LSE_OUT',2:'LSE_IN'})
def c20(ref,x,y,a): part(ref,'Device:C','20pF',C0,'0402CG200J500NT','C1554',x,y,90,{1:a,2:G})
c20('C47',59.65,91.8,'LSE_OUT'); c20('C48',65.1,91.4,'LSE_IN')
# daughter board socket in Pmod pin order, with its own current-limited 3.3 V (about 0.27 A) and 220 ohm in every signal. The daughter board hangs down over the key pins, 11 mm behind this board
HOLE5=(40.475,37.3); JX,JY=72.975,56.295; q='S1_'; VS=q+'3V3'
part('J5','Connector_Generic:Conn_02x06_Odd_Even','DAUGHTER BOARD','Connector_PinHeader_2.54mm:PinHeader_2x06_P2.54mm_Vertical','','',JX,JY,270,
  {1:q+'CS',3:q+'MOSI',5:q+'MISO',7:q+'SCK',9:G,11:VS,2:q+'IRQ',4:q+'RST',6:'SLX_SCL',8:'SLX_SDA',10:G,12:VS},False)
def r2(ref,x,y,rot,a,b): part(ref,'Device:R','220',R0,'0402WGF2200TCE','C25091',x,y,rot,{1:a,2:b})
for i,(a,b) in enumerate((('SL1_CS','CS'),('SL_MOSI','MOSI'),('SL_MISO','MISO'),('SL_SCK','SCK'),('SL_IRQ','IRQ'))): r2(f'R{90+i}',73.0-i*2.2,50.2,270,a,q+b)
part('U9','HSM5A:TPS2553','TPS2553','Package_TO_SOT_SMD:SOT-23-6','TPS2553DBVR','C55266',54.0,53.0,180,{1:V,2:G,3:'SL_EN',5:q+'ILIM',6:VS})
part('R95','Device:R','100k',R0,'0402WGF1003TCE','C25741',54.0,49.8,0,{1:q+'ILIM',2:G})
r('R96','10k',61.0,50.2,90,VS,q+'RST'); c('C96','1uF',59.6,50.2,90,q+'RST'); r('R97','1k',47.0,54.0,90,VS,G)
c('C97','10uF',49.0,53.5,90,VS); c('C98','100nF',58.0,56.0,90,VS); c('C99','1uF',57.5,52.0,90,V); r('R89','10k',50.6,49.8,90,'SL_EN',G)
JO='Jumper:SolderJumper-2_P1.3mm_Open_RoundedPad1.0x1.5mm'
for i,(n,k) in enumerate((('SCL','CLOCK'),('SDA','DATA'))): part(f'JP{3+i}','Jumper:SolderJumper_2_Open','I2C '+k,JO,'','',80.0+4.5*i,50.0,0,{1:'SCR_'+n,2:'SLX_'+n},False)
# keys. Each BAV99 splits one column pin into two lines, so 3 column pins and 4 row pins read up to 24 keys. A lines: column low, read rows. B lines: row low, read columns
for i in(1,2,3): part(f'D{4+i}','Device:D_Dual_Series_AKC','BAV99','Package_TO_SOT_SMD:SOT-23','BAV99,215','C2500',42.5+4.4*i,70.6,90,{1:f'K{i}A',2:f'K{i}B',3:f'COL{i}'} if i<3 else {1:'K3A',3:'COL3'})
KEYS=('0 A B C ENTER','1 2 3 D DOWN','4 5 6 E UP','7 8 9 F BACK'); LINES=('K1A','K1B','K2A','K2B','K3A'); MX='Button_Switch_Keyboard:SW_Cherry_MX_1.00u_PCB'; PX=19.05; KX,KY=11.9,7.4
def key(ref,name,cx,cy,n): part(ref,'Switch:SW_Push',name,MX,'','',round(W-(cx-2.54),3),round(cy-5.08,3),180,n,False); FRONT.add(ref)   # cx, cy: key centre seen from the front
for j,t in enumerate(KEYS):
    for i,k in enumerate(t.split()): key(f'SW{11+j*5+i}',k,KX+PX*i,KY+PX*j,{1:LINES[i],2:f'ROW{j+1}'})
key('SW31','APPROVE',86.0,88.4,{1:'BTN_OK',2:G})
# screen, upside down on the front with its picture turned by software, so that it clears the keys. JP1 and JP2 set which of its first two pins is ground
SCX=57.0; part('J3','Connector:Conn_01x04_Pin','SCREEN','Connector_PinSocket_2.54mm:PinSocket_1x04_P2.54mm_Vertical','','',W-SCX-3.81,76.6,270,{1:'SCR_P1',2:'SCR_P2',3:'SCR_SCL',4:'SCR_SDA'},False); FRONT.add('J3')
JP='Jumper:SolderJumper-3_P1.3mm_Bridged12_RoundedPad1.0x1.5mm'
part('JP1','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',36.6,72.8,0,{1:G,2:'SCR_P1',3:V},False); part('JP2','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',36.6,69.6,0,{1:V,2:'SCR_P2',3:G},False)
r('R71','4.7k',49.8,76.6,90,V,'SCR_SCL'); r('R72','4.7k',51.2,76.6,90,V,'SCR_SDA')
L3='LED_THT:LED_D3.0mm'
part('D1','Device:LED','GREEN',L3,'','',89.0,77.6,0,{1:'LG',2:V},False); part('D2','Device:LED','RED',L3,'','',83.0,77.6,0,{1:G,2:'LR'},False); FRONT|={'D1','D2'}
r('R41','1k',87.0,75.4,180,'LG','LED'); r('R42','1k',82.6,75.0,180,'LR','LED')
part('TP1','HSM:TESTPAD','CASE SWITCH',TP,'','',57.6,97.6,0,{1:'CASE'},False); part('TP2','HSM:TESTPAD','CASE GND',TP,'','',60.2,97.6,0,{1:G},False)
HOLES=((3.6,96.4),(96.4,96.4),(21.425,16.925),(78.575,16.925),(21.425,55.025),(78.575,55.025),HOLE5)
for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M2.5','MountingHole:MountingHole_2.7mm_M2.5','','',x,y,0,{},False)
