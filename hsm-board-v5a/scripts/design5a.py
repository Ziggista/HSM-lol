"""Version 5a "Large": parts, nets and positions. Built from version 5's list: its main chip, supply, USB and storage block keeps its layout, moved by DX, DY.
Positions are in mm from the lower left corner of a 100 x 100 mm board, y up; angle as KiCad shows it."""
import design5 as d5
from design5 import V,G,R0,C0,SO,LD,BT,TP,part,r,c
W,H=100.0,100.0; DX,DY=36.2,2.0; P=d5.P
for k in ('J5','Q1','R80','R81','C80','SW3','SW4','H1','H2','H3','H4','TP1','TP2','D1','D2','R61','R62'): del P[k]
for k,p in list(P.items()): P[k]=(*p[:5],round(p[5]+DX,3),round(p[6]+DY,3),*p[7:])
MCU=dict(d5.MCU)
for n in (9,15,16,17,20,21,22,23,24,25): MCU.pop(n)
MCU.update({1:'VBAT',3:'LSE_IN',4:'LSE_OUT',9:'BTN_OK',16:'F_CS',17:'F_SCK',22:'F_IO3',23:'F_IO2',24:'F_IO1',25:'F_IO0',   # 64 MB flash, OCTOSPI port 1
 36:'ROW4',38:'ROW2',39:'ROW3',41:'ROW1',50:'LED',14:'COL1',15:'COL2',61:'COL3', # keypad, lights
 20:'SL1_CS',21:'SL_SCK',26:'SL2_CS',56:'SL_MISO',57:'SL_MOSI',55:'SL_IRQ',40:'SL_EN',          # daughter boards, SPI1
 42:'SER_TX',43:'SER_RX',58:'SCR_SCL',59:'SCR_SDA'})                                         # USART1, I2C1
u=P['U1']; P['U1']=(*u[:8],{str(k):v for k,v in MCU.items()},u[9])
# 64 MB flash. The IQ version leaves the factory with its four data lines switched on
part('U7','Memory_Flash:W25Q32JVZP','W25Q512JVEIQ','Package_SON:WSON-8-1EP_8x6mm_P1.27mm_EP3.4x4.3mm','W25Q512JVEIQ','C7389628',57.5,10.5,90,{1:'F_CS',2:'F_IO1',3:'F_IO2',4:G,5:'F_IO0',6:'F_SCK',7:'F_IO3',8:V,9:G})
c('C70','100nF',52.6,13.0,90,V); r('R70','10k',52.6,9.4,90,V,'F_CS')
# RS-232 console, Cisco pin order: 3 out, 6 in, 4 and 5 ground, 2-7 and 1-8 joined
part('U8','Interface_UART:MAX232','MAX3232ESE+T','Package_SO:SOIC-16_3.9x9.9mm_P1.27mm','MAX3232ESE+T','C15846',72.0,53.0,0,{1:'CP1A',2:'RS_VP',3:'CP1B',4:'CP2A',5:'CP2B',6:'RS_VN',10:G,11:'SER_TX',12:'SER_RX',13:'RS_RX',14:'RS_TX',15:G,16:V})
def c2(ref,x,y,rot,a,b): part(ref,'Device:C','100nF',C0,'CL05B104KA5NNNC','C1525',x,y,rot,{1:a,2:b})
c2('C81',66.8,56.9,90,'CP1A','CP1B'); c2('C82',66.8,53.0,90,'CP2A','CP2B'); c('C83','100nF',65.4,55.0,90,'RS_VP'); c('C84','100nF',66.8,49.6,90,'RS_VN'); c('C85','100nF',77.6,58.2,0,V)
part('D3','Device:D_TVS_Dual_AAC','PESD15VL2BT','Package_TO_SOT_SMD:SOT-23','PESD15VL2BT,215','C38838',79.0,53.5,180,{1:'RS_TX',2:'RS_RX',3:G})
part('J3','Connector:8P8C','CONSOLE','Connector_RJ:RJ45_Amphenol_54602-x08_Horizontal','54602-908LF','C2847314',86.3,49.55,90,{1:'RTS_CTS',8:'RTS_CTS',2:'DTR_DSR',7:'DTR_DSR',3:'RS_TX',6:'RS_RX',4:G,5:G},False)
# plug-in OLED. JP1 and JP2 swap power and ground for modules sold the other way round
part('J4','Connector:Conn_01x04_Pin','SCREEN','Connector_PinSocket_2.54mm:PinSocket_1x04_P2.54mm_Vertical','','',54.0,66.5,90,{1:'SCR_P1',2:'SCR_P2',3:'SCR_SCL',4:'SCR_SDA'},False)
JP='Jumper:SolderJumper-3_P1.3mm_Bridged12_RoundedPad1.0x1.5mm'
part('JP1','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',46.5,66.5,0,{1:G,2:'SCR_P1',3:V},False); part('JP2','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',46.5,63.3,0,{1:V,2:'SCR_P2',3:G},False)
r('R71','4.7k',56.0,62.6,0,V,'SCR_SCL'); r('R72','4.7k',60.0,62.6,0,V,'SCR_SDA'); c('C71','1uF',50.2,62.6,0,V)
# front panel (daughter-boards/keypad): 20 keys, APPROVE, screen and lights on a 20-way ribbon cable. Each BAV99 splits one column pin into two lines,
# so 3 column pins and 4 row pins read up to 24 keys. A lines: column low, read rows. B lines: row low, read columns
part('J7','Connector_Generic:Conn_02x10_Odd_Even','KEYPAD','Connector_IDC:IDC-Header_2x10_P2.54mm_Vertical','','',10.5,50.0,90,
  {1:V,2:G,3:'SCR_SCL',4:G,5:'SCR_SDA',6:G,7:'LED',8:G,9:'BTN_OK',10:G,11:'ROW1',12:'ROW2',13:'ROW3',14:'ROW4',15:'K1A',16:'K1B',17:'K2A',18:'K2B',19:'K3A',20:'K3B'},False)
for i in(1,2,3): part(f'D{4+i}','Device:D_Dual_Series_AKC','BAV99','Package_TO_SOT_SMD:SOT-23','BAV99,215','C2500',25.0+4.5*i,42.5,90,{1:f'K{i}A',2:f'K{i}B',3:f'COL{i}'})
# one pin for both lights: low is green, high is red, floating is off
r('R61','1k',14.4,9.5,0,'LED','LED_G_K'); r('R62','1k',14.4,6.5,0,'LED','LED_R_A')
part('D1','Device:LED','GREEN',LD,'KT-0603G','C12624',10.6,9.5,0,{1:'LED_G_K',2:V}); part('D2','Device:LED','RED',LD,'KT-0603R','C2286',10.6,6.5,0,{1:G,2:'LED_R_A'})
part('TP1','HSM:TESTPAD','CASE SWITCH',TP,'','',58.5,59.6,0,{1:'CASE'},False); part('TP2','HSM:TESTPAD','CASE GND',TP,'','',61.04,59.6,0,{1:G},False)
# clock and coin cell. D4 feeds the chip's battery pin from 3.3 V or the cell, whichever is higher, and never charges the cell. R47 limits the current if D4 fails
c6=P['C6']; P['C6']=(*c6[:8],{'1':'VBAT','2':G},c6[9])
P['J2']=(*P['J2'][:8],{k:v for k,v in P['J2'][8].items() if k!='5'},False)
part('BT1','Device:Battery_Cell','CR2032','Battery:BatteryHolder_Keystone_3034_1x20mm','','',52.0,46.5,0,{1:'BATT',2:G},False)
part('D4','Device:D_Schottky_Dual_CommonCathode_AAK','BAT54C','Package_TO_SOT_SMD:SOT-23','BAT54C','C22466350',57.2,33.6,0,{1:V,2:'BATT_R',3:'VBAT'}); r('R47','1k',57.2,31.2,0,'BATT','BATT_R')
part('Y2','Device:Crystal','32.768kHz','Crystal:Crystal_SMD_3215-2Pin_3.2x1.5mm','Q13FC13500004','C32346',62.4,34.2,0,{1:'LSE_OUT',2:'LSE_IN'})
def c20(ref,x,y,a): part(ref,'Device:C','20pF',C0,'0402CG200J500NT','C1554',x,y,90,{1:a,2:G})
c20('C47',59.65,33.8,'LSE_OUT'); c20('C48',65.1,33.4,'LSE_IN')
# two daughter board sockets in Pmod pin order: 1-6 are pads 1,3,5,7,9,11 and 7-12 are pads 2,4,6,8,10,12. Each has its own current-limited 3.3 V
# (about 0.27 A), and 220 ohm in every signal, so a burnt daughter board can't pull the main chip down with it. SL_EN high turns both on.
SLOT={1:(8.0,72.0),2:(52.0,72.0)}; SX,SY,HX,HY=4.0,2.5,36.5,21.5
def r2(ref,x,y,rot,a,b): part(ref,'Device:R','220',R0,'0402WGF2200TCE','C25091',x,y,rot,{1:a,2:b})
for k,(ox,oy) in SLOT.items():
    q=f'S{k}_'; B=80+10*k; VS=q+'3V3'
    part(f'J{4+k}','Connector_Generic:Conn_02x06_Odd_Even',f'SLOT {k}','Connector_PinHeader_2.54mm:PinHeader_2x06_P2.54mm_Vertical','','',ox+SX,oy+SY,90,
      {1:q+'CS',3:q+'MOSI',5:q+'MISO',7:q+'SCK',9:G,11:VS,2:q+'IRQ',4:q+'RST',6:'SLX_SCL',8:'SLX_SDA',10:G,12:VS},False)
    for i,(a,b) in enumerate((('SL%d_CS'%k,'CS'),('SL_MOSI','MOSI'),('SL_MISO','MISO'),('SL_SCK','SCK'),('SL_IRQ','IRQ'))): r2(f'R{B+i}',ox+5.0+i*2.2,oy+9.0,90,a,q+b)
    part(f'U{8+k}','HSM5A:TPS2553','TPS2553','Package_TO_SOT_SMD:SOT-23-6','TPS2553DBVR','C55266',ox+24.0,oy+9.0,0,{1:V,2:G,3:'SL_EN',5:q+'ILIM',6:VS})
    part(f'R{B+5}','Device:R','100k',R0,'0402WGF1003TCE','C25741',ox+24.0,oy+12.2,0,{1:q+'ILIM',2:G})
    r(f'R{B+6}','10k',ox+18.0,oy+9.0,90,VS,q+'RST'); c(f'C{B+6}','1uF',ox+18.0,oy+12.2,90,q+'RST'); r(f'R{B+7}','1k',ox+30.5,oy+9.0,90,VS,G)
    c(f'C{B+7}','10uF',ox+28.0,oy+12.5,90,VS); c(f'C{B+8}','100nF',ox+28.0,oy+5.5,90,VS); c(f'C{B+9}','1uF',ox+20.6,oy+6.0,90,V)
    part(f'H{4+k}','HSM:MountingHole','M2.5','MountingHole:MountingHole_2.7mm_M2.5','','',ox+HX,oy+HY,0,{},False)
r('R89','10k',49.8,79.0,90,'SL_EN',G)
JO='Jumper:SolderJumper-2_P1.3mm_Open_RoundedPad1.0x1.5mm'
for i,(n,k) in enumerate((('SCL','CLOCK'),('SDA','DATA'))): part(f'JP{3+i}','Jumper:SolderJumper_2_Open','I2C '+k,JO,'','',67.3,66.6-2.6*i,0,{1:'SCR_'+n,2:'SLX_'+n},False)
HOLES=((3.6,3.6),(96.4,3.6),(3.6,96.4),(96.4,96.4))
for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M3','MountingHole:MountingHole_3.2mm_M3','','',x,y,0,{},False)
