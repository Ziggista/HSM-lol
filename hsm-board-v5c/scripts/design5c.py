"""Version 5c "Large", compact main board: parts, nets and positions, seen from the top, y up. Every chip is on the top side. The keys are on a separate board (keys/).
Built from version 5's list, whose main chip, supply, USB and storage block keeps its layout, moved by DX, DY."""
import design5 as d5
from design5 import V,G,R0,C0,SO,LD,TP,part,r,c
W,H=85.0,48.0; DX,DY=21.2,8.0; P=d5.P
for k in ('J5','Q1','R80','R81','C80','SW1','SW3','SW4','H1','H2','H3','H4','TP1','TP2'): del P[k]
for k,p in list(P.items()): P[k]=(*p[:5],round(p[5]+DX,3),round(p[6]+DY,3),*p[7:])
MCU=dict(d5.MCU)
for n in (9,15,16,17,20,21,22,23,24,25): MCU.pop(n)
MCU.update({1:'VBAT',3:'LSE_IN',4:'LSE_OUT',9:'BTN_OK',16:'F_CS',17:'F_SCK',22:'F_IO3',23:'F_IO2',24:'F_IO1',25:'F_IO0',   # 64 MB flash, OCTOSPI port 1
 36:'ROW4',38:'ROW2',39:'ROW3',41:'ROW1',50:'LED',14:'COL1',15:'COL2',61:'COL3', # keys, lights
 20:'W_CS',21:'W_SCK',56:'W_MISO',57:'W_MOSI',26:'W_IRQ',40:'W_RST',             # W72, SPI1. Drive W_RST low or let it float, never high. Pin 55 is the trace pin, SWO
 42:'SER_TX',43:'SER_RX',58:'SCR_SCL',59:'SCR_SDA'})                             # USART1, I2C1
def mv(ref,x,y,rot=None): p=P[ref]; P[ref]=(*p[:5],x,y,p[7] if rot is None else rot,*p[8:])
u=P['U1']; P['U1']=(*u[:8],{str(k):v for k,v in MCU.items()},u[9])
part('SW1','Switch:SW_Push','BOOT','Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A','TS-1187A-B-A-B','C318884',72.05,40.2,0,{1:V,2:'BOOT0'})
mv('J2',P['J2'][5],44.95); mv('R10',67.55,P['R10'][6])
# 64 MB flash. The IQ version leaves the factory with its four data lines switched on
part('U7','Memory_Flash:W25Q32JVZP','W25Q512JVEIQ','Package_SON:WSON-8-1EP_8x6mm_P1.27mm_EP3.4x4.3mm','W25Q512JVEIQ','C7389628',48.0,19.0,90,{1:'F_CS',2:'F_IO1',3:'F_IO2',4:G,5:'F_IO0',6:'F_SCK',7:'F_IO3',8:V,9:G})
c('C70','100nF',43.1,21.5,90,V); r('R70','10k',43.1,17.9,90,V,'F_CS')
for k,q in{'U3':(35.2,27.6,'R55','R56','R57','C43'),'U4':(35.2,37.6,'R58','R59','R60','C44')}.items():
    ax,ay=q[0]-P[k][5],q[1]-P[k][6]
    for n in(k,*q[2:]): mv(n,round(P[n][5]+ax,3),round(P[n][6]+ay,3))
# second USB-C socket: serial console. The CH340C runs from the box's own 3.3 V, so the PC sees the port only while the box is on, and this socket never powers the box
part('J4','Connector:USB_C_Receptacle_USB2.0_14P','TYPE-C-31-M-12','Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12','TYPE-C-31-M-12','C165948',3.8,20.0,270,{'A1':G,'A12':G,'B1':G,'B12':G,'S1':G,'A4':'VBUS_SER','A9':'VBUS_SER','B4':'VBUS_SER','B9':'VBUS_SER','A5':'SER_CC1','B5':'SER_CC2','A6':'SER_DP','B6':'SER_DP','A7':'SER_DM','B7':'SER_DM'})
part('U11','HSM:USBLC6-2SC6','USBLC6-2SC6','Package_TO_SOT_SMD:SOT-23-6','USBLC6-2SC6','C7519',12.4,19.0,0,{1:'SER_DP',2:G,3:'SER_DM',4:'SER_DM',5:'VBUS_SER',6:'SER_DP'})
r('R81','5.1k',11.0,15.4,0,'SER_CC1',G); r('R82','5.1k',11.0,22.7,0,'SER_CC2',G)
part('U8','HSM5A:CH340C','CH340C','Package_SO:SOIC-16_3.9x9.9mm_P1.27mm','CH340C','C84681',22.4,18.0,90,{1:G,2:'CH_TX',3:'CH_RX',4:V,5:'SER_DP',6:'SER_DM',16:V})
r('R83','1k',29.6,15.0,90,'CH_TX','SER_RX'); r('R84','1k',30.8,15.0,90,'SER_TX','CH_RX'); c('C81','100nF',16.2,22.6,90,V); c('C82','100nF',15.7,15.0,90,V)
# clock and coin cell. Two plain double diodes, one half of each used, feed the battery pin from 3.3 V or the cell, whichever is higher, and never charge the cell. R47 limits the current if D9 fails
c6=P['C6']; P['C6']=(*c6[:8],{'1':'VBAT','2':G},c6[9])
part('BT1','Device:Battery_Cell','CR2032','Battery:BatteryHolder_Keystone_3034_1x20mm','','',17.6,36.6,0,{1:'BATT',2:G},False)
def dd(ref,x,y,rot,n): part(ref,'Device:D_Dual_Series_AKC','BAV99','Package_TO_SOT_SMD:SOT-23','BAV99,215','C2500',x,y,rot,n)
dd('D8',42.4,39.2,0,{1:V,3:'VBAT'}); dd('D9',42.4,35.6,0,{1:'BATT_R',3:'VBAT'}); r('R47','1k',42.2,33.2,0,'BATT','BATT_R')
part('Y2','Device:Crystal','32.768kHz','Crystal:Crystal_SMD_3215-2Pin_3.2x1.5mm','Q13FC13500004','C32346',47.4,40.2,0,{1:'LSE_OUT',2:'LSE_IN'})
def c20(ref,x,y,a): part(ref,'Device:C','20pF',C0,'0402CG200J500NT','C1554',x,y,90,{1:a,2:G})
c20('C47',44.9,41.35,'LSE_OUT'); c20('C48',50.1,39.4,'LSE_IN')
# NXP W72 signing chip. Switch 6 is off when the board arrives, so the 3.3 V rail can be measured before this chip gets any power. Leave U10 off for a box without it
WV='W72_3V3'; WX,WY=56.0,7.6
part('U10','HSM:MCXW727','MCXW727AMFTBT','hsm:NXP_SOT619-17_HVQFN48','MCXW727AMFTBT','C49310187',WX,WY,0,{32:'W_XA',33:'W_XB',**{k:WV for k in(4,6,15,21,29,34)},1:'W_MISO',46:'W_CS',48:'W_SCK',47:'W_MOSI',10:'W_BOOT',43:'W_IRQ',23:'W_RST',8:'W_DIO',9:'W_CLK',24:'W_NMI',16:'W_CORE',41:'W_CORE',22:'W_SYS',19:G,49:G})
w=lambda ref,val,dx,dy,rot,n: c(ref,val,round(WX+dx,2),round(WY+dy,2),rot,n)
w('C20','100nF',-7.1,2.1,180,WV); w('C21','100nF',-7.1,.3,180,WV); w('C22','4.7uF',-1.9,-6.1,270,WV); w('C23','1uF',2.9,-6.1,270,WV); w('C24','100nF',7.5,-1.3,0,WV); w('C25','100nF',7.5,3.9,0,WV)
w('C26','4.7uF',-.5,-6.1,270,'W_CORE'); w('C27','1uF',.9,6.1,90,'W_CORE'); w('C28','100nF',-.5,6.1,90,'W_CORE'); w('C29','4.7uF',4.4,-6.1,270,'W_SYS'); w('C85','100nF',1.8,-5.58,270,'W_SYS')
c('C30','10uF',67.0,12.6,0,WV); c('C31','100nF',67.2,6.0,0,'W_RST')
r('R91','10k',67.2,1.6,0,WV,'W_NMI'); r('R92','4.7k',44.5,5.1,0,'W_BOOT',G); r('R93','10k',63.5,13.2,0,WV,'W_IRQ'); r('R94','10k',44.5,10.4,0,WV,'W_CS'); r('R95','10k',67.2,4.2,0,WV,'W_RST')
# switch 6 turns the W72 on through Q1, because the switch itself is only rated for 25 mA. C84 slows it, so the W72's capacitors don't pull 3.3 V down
part('Q1','Transistor_FET:Q_PMOS_GSD','AO3401A','Package_TO_SOT_SMD:SOT-23','AO3401A','C15127',67.4,9.5,180,{1:'W72_G',2:V,3:WV})
r('R111','10k',69.9,8.6,90,V,'W72_G'); part('C84','Device:C','100nF',C0,'CL05B104KA5NNNC','C1525',69.9,10.9,90,{1:'W72_G',2:V}); r('R112','1k',69.9,13.2,90,'W72_G','W72_EN')
# solder bridge that starts NXP's loader. Not on the DIP switch, because it could replace the W72's firmware, so it belongs behind the case's seal
part('JP6','Jumper:SolderJumper_2_Open','W72 LOADER','Jumper:SolderJumper-2_P1.3mm_Open_RoundedPad1.0x1.5mm','','',44.5,7.6,0,{1:WV,2:'W_BOOT'},False)
part('J8','Connector:Conn_01x05_Pin','W72 DEBUG','Connector_PinHeader_2.54mm:PinHeader_1x05_P2.54mm_Vertical','','',75.6,13.8,0,{1:WV,2:'W_DIO',3:'W_CLK',4:'W_RST',5:G},False)
# measuring holes for a logic analyser, on the W72's and SE052F's wires
part('J9','Connector:Conn_01x06_Pin','W72 WIRES','Connector_PinHeader_2.54mm:PinHeader_1x06_P2.54mm_Vertical','','',33.4,12.85,90,{1:'W_CS',2:'W_SCK',3:'W_MISO',4:'W_MOSI',5:'W_IRQ',6:G},False)
part('J10','Connector:Conn_01x05_Pin','SE052F WIRES','Connector_PinHeader_2.54mm:PinHeader_1x05_P2.54mm_Vertical','','',53.25,16.5,90,{1:V,2:'SE_SDA',3:'SE_SCL',4:G,5:'SPARE'},False)
def tp(ref,name,x,y,n): part(ref,'HSM:TESTPAD',name,TP,'','',x,y,0,{1:n},False)
tp('TP3','W72 1.8V',72.3,12.2,'W_SYS'); tp('TP4','W72 1.1V',72.3,9.3,'W_CORE'); tp('TP5','3.3V',80.6,13.4,V); tp('TP6','GND',80.6,10.2,G)
part('J11','Connector:Conn_01x02_Pin','CASE SWITCH','Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical','','',54.4,45.9,90,{1:'CASE',2:G},False)
# empty place for the W72's 32 MHz crystal, in case its security part turns out to need one. The W72 has its own load capacitors
part('Y3','Device:Crystal_GND24','32MHz, leave off','Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm','','',63.2,9.0,0,{1:'W_XA',2:G,3:'W_XB',4:G},False)
# keys, on their own board. Each BAV99 splits one column pin into two lines, so 3 column pins and 4 row pins read up to 24 keys. A lines: column low, read rows. B lines: row low, read columns
for i in(1,2,3): dd(f'D{4+i}',16.0+3.8*i,23.75,270,{1:f'K{i}A',2:f'K{i}B',3:f'KCOL{i}'} if i<3 else {1:'KD3A',2:'ZERO',3:'COL3'})
KEYPINS={1:'KEY_LED',2:'K1A',3:'K1B',4:'K2A',5:'K2B',6:'K3A',7:'ROW1',8:'ROW2',9:'ROW3',10:'ROW4',11:'KBTN_OK',12:G}
part('J7','Connector_Generic:Conn_01x12','KEYS','Connector_PinHeader_2.54mm:PinHeader_1x12_P2.54mm_Vertical','','',9.0,2.6,90,KEYPINS,False)
# DIP switch. 1 to 3 cut the key board's columns off and 4 its OK. 5 arms the wipe: it is a key position of its own, line 3B and row 4, on the main chip's side of the cut, so it reads with the key board off. 6 powers the W72, 7 is spare, 8 pulls the backup chips' W pins low. U12 can read 6 to 8. SW2 is APPROVE on this board and works with the keys off
part('SW4','Switch:SW_DIP_x08','1-4 KEYS, 5 ZEROISE ARM, 6 W72 POWER, 7 SPARE, 8 LOCK','Button_Switch_SMD:SW_DIP_SPSTx08_Slide_KingTek_DSHP08TS_W7.62mm_P1.27mm','DSHP08TSGET','C40738',22.6,9.2,90,{1:'KCOL1',2:'KCOL2',3:'K3A',4:'KBTN_OK',5:'ZERO',6:G,7:G,8:G,9:'BK_W',10:'SET7',11:'W72_EN',12:'ROW4',13:'BTN_OK',14:'KD3A',15:'COL2',16:'COL1'})
# fixed links for a production board without the DIP switch, one under each switch, so only one of the two can be fitted. Left empty on every board with a DIP switch.
# Production fits R121 to R124 (key board) and R126 (W72 power). Never R125: it would leave the wipe armed. R128 would lock the backups for good
S4=P['SW4'][8]
for i in range(8): part(f'R{121+i}','Device:R','0R, leave off',R0,'','',round(22.6+1.27*(i-3.5),3),9.2,90,{1:S4[str(i+1)],2:S4[str(16-i)]},False)
part('SW2','Switch:SW_Push','APPROVE','Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A','TS-1187A-B-A-B','C318884',12.6,9.2,0,{1:'BTN_OK',2:G})
part('SW3','Switch:SW_Push','RESET','Button_Switch_SMD:SW_Push_1P1T_XKB_TS-1187A','TS-1187A-B-A-B','C318884',4.75,9.2,0,{1:'NRST',2:G})
# debug lights, on an expander on the screen's I2C wires, address 0x20. Its pin 16 goes to the SE052F row for a later chip, and pin 20 is grounded to mark this board, rev C, for the firmware. The main chip has no free pins. It only reads the switches
part('U12','Interface_Expansion:PCA9555PW','TCA9555PWR','Package_SO:TSSOP-24_4.4x7.8mm_P0.65mm','TCA9555PWR','C465732',36.6,19.3,90,{2:G,3:G,21:G,12:G,24:V,22:'SCR_SCL',23:'SCR_SDA',**{4+i:f'L{i}' for i in range(8)},13:'W72_EN',14:'W_BOOT',15:'BK_W',16:'SPARE',17:'AP_LIT',18:'SET7',20:G})
c('C83','100nF',30.9,21.6,90,V)
for i in range(8):
    x=round(30.6+1.6*i,2); part(f'D{11+i}','Device:LED','RED',LD,'KT-0603R','C2286',x,9.3,90,{1:f'LK{i}',2:V}); r(f'R{101+i}','1k',x,6.55,90,f'L{i}',f'LK{i}')
# APPROVE lights: D21 by SW2, and one on the key board through pin 1 of J7. U12 pin 17 high lights both, and R117 keeps them dark until firmware sets the pin up.
# Q2 darkens the key board's light while switch 4 is off or the key is down: R116 then holds KBTN_OK low, Q2 conducts and holds the light's feed near 1 V
part('D21','Device:LED','GREEN',LD,'KT-0603G','C12624',13.1,13.35,0,{1:G,2:'LA'}); r('R114','1k',13.6,14.95,180,'AP_LIT','LA'); r('R117','10k',13.6,16.1,180,'AP_LIT',G)
r('R115','1k',30.4,24.2,180,'AP_LIT','KEY_LED'); part('R116','Device:R','1M',R0,'0402WGF1004TCE','C26083',30.2,12.75,0,{1:'KBTN_OK',2:G})
part('Q2','Transistor_FET:Q_PMOS_GSD','AO3401A','Package_TO_SOT_SMD:SOT-23','AO3401A','C15127',30.0,18.4,0,{1:'KBTN_OK',2:'KEY_LED',3:G})
# two lights that need no firmware: 3.3 V, and the W72's supply behind Q1
part('D19','Device:LED','GREEN',LD,'KT-0603G','C12624',71.8,6.1,0,{1:G,2:'LW'}); r('R109','1k',71.8,4.8,0,WV,'LW')
part('D20','Device:LED','GREEN',LD,'KT-0603G','C12624',71.8,3.4,0,{1:G,2:'LP'}); r('R110','1k',71.8,2.1,0,V,'LP')
# screen, plugged in above the coin cell and the backup chips. JP1 and JP2 set which of its first two pins is ground
part('J3','Connector:Conn_01x04_Pin','SCREEN','Connector_PinSocket_2.54mm:PinSocket_1x04_P2.54mm_Vertical','','',31.2,45.9,90,{1:'SCR_P1',2:'SCR_P2',3:'SCR_SCL',4:'SCR_SDA'},False)
JP='Jumper:SolderJumper-3_P1.3mm_Bridged12_RoundedPad1.0x1.5mm'
part('JP1','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',44.6,46.45,0,{1:G,2:'SCR_P1',3:V},False); part('JP2','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',44.6,43.7,0,{1:V,2:'SCR_P2',3:G},False)
r('R71','4.7k',49.6,45.5,90,V,'SCR_SCL'); r('R72','4.7k',50.9,45.5,90,V,'SCR_SDA')
LG=P['D1']; P['D1']=(*LG[:5],68.2,25.6,0,{'1':'LG','2':V},True); P['D2']=(*P['D2'][:5],72.4,25.6,0,{'1':G,'2':'LR'},True)
del P['R61'],P['R62']; r('R41','1k',67.8,23.8,0,'LG','LED'); r('R42','1k',72.2,23.8,0,'LR','LED')
for k in('U3','U4','R56','R59'): P[k]=(*P[k][:8],{a:'BK_W' if n in('U3_W','U4_W') else n for a,n in P[k][8].items()},P[k][9])   # one lock for both
assert sum('BK_W' in P[k][8].values() for k in P)==7,[k for k in P if 'BK_W' in P[k][8].values()]
HOLES=((3.2,3.2),(81.8,3.2),(3.2,44.8),(81.8,44.8))
for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M2.5','MountingHole:MountingHole_2.7mm_M2.5','','',x,y,0,{},False)
# the W72 has its own 3.3 V island in the power layer: x0,y0,x1,y1
ISLAND=(42.6,.4,68.0,14.2)
