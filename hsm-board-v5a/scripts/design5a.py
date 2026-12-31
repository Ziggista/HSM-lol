"""Version 5a "Large": parts, nets and positions. Built from version 5's list: its main chip, supply, USB and storage block keeps its layout, moved by DX, DY.
Positions are in mm from the lower left corner of a 100 x 70 mm board, y up; angle as KiCad shows it."""
import design5 as d5
from design5 import V,G,R0,C0,SO,LD,BT,TP,part,r,c
W,H=100.0,70.0; DX,DY=36.2,2.0; P=d5.P
for k in ('J5','Q1','R80','R81','C80','SW3','SW4','H1','H2','H3','H4','TP1','TP2','D1','D2','R61','R62'): del P[k]
for k,p in list(P.items()): P[k]=(*p[:5],round(p[5]+DX,3),round(p[6]+DY,3),*p[7:])
MCU=dict(d5.MCU)
for n in (9,15,16,17,20,21,22,23,24,25): MCU.pop(n)
MCU.update({9:'BTN_OK',16:'F_CS',17:'F_SCK',22:'F_IO3',23:'F_IO2',24:'F_IO1',25:'F_IO0',   # 64 MB flash, OCTOSPI port 1
 36:'ROW4',38:'ROW2',39:'ROW3',41:'ROW1',40:'LED_G',50:'LED_R',56:'COL1',57:'COL2',61:'COL3', # keypad, lights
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
# keypad 1-9, * 0 #, then APPROVE on its own pin
KEY='Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A'; KX=(9.0,22.0,35.0); KY=(59.0,47.0,35.0,23.0); KN='123456789*0#'
for i,k in enumerate(KN): part(f'SW{11+i}','Switch:SW_Push',{'*':'STAR','#':'HASH'}.get(k,k),KEY,'TS-1187A-B-A-B','C318884',KX[i%3],KY[i//3],0,{1:f'COL{i%3+1}',2:f'ROW{i//3+1}'})
part('SW3','Switch:SW_Push','APPROVE',KEY,'TS-1187A-B-A-B','C318884',35.0,8.0,0,{1:'BTN_OK',2:G})
r('R61','1k',14.4,9.5,0,'LED_G','LED_G_K'); r('R62','1k',14.4,6.5,0,'LED_R','LED_R_K')
part('D1','Device:LED','GREEN',LD,'KT-0603G','C12624',10.6,9.5,0,{1:'LED_G_K',2:V}); part('D2','Device:LED','RED',LD,'KT-0603R','C2286',10.6,6.5,0,{1:'LED_R_K',2:V})
part('TP1','HSM:TESTPAD','CASE SWITCH',TP,'','',44.0,57.0,0,{1:'CASE'},False); part('TP2','HSM:TESTPAD','CASE GND',TP,'','',46.54,57.0,0,{1:G},False)
HOLES=((3.6,3.6),(96.4,3.6),(3.6,66.4),(96.4,66.4))
for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M3','MountingHole:MountingHole_3.2mm_M3','','',x,y,0,{},False)
