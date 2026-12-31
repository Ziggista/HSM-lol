"""Daughter boards for "Large": parts, nets and positions, in mm from the lower left corner of a 40 x 25 mm board, y up. Socket and screw hole match the main board."""
import sys; import design5 as d5
from design5 import V,G,R0,C0,part,r,c
P=d5.P; P.clear(); W,H=40.0,25.0; NAME=sys.argv[1] if len(sys.argv)>1 and sys.argv[1] in('TPM32','W72','BLANK','KEYPAD') else __import__('os').environ['DB']
HOLES=((36.5,21.5),); TPS='TestPoint:TestPoint_THTPad_D1.5mm_Drill0.7mm'
if NAME!='KEYPAD': part('J1','Connector_Generic:Conn_02x06_Odd_Even','TO MAIN BOARD','Connector_PinHeader_2.54mm:PinHeader_2x06_P2.54mm_Vertical','','',4.0,2.5,90,
  {1:'CS',3:'MOSI',5:'MISO',7:'SCK',9:G,11:V,2:'IRQ',4:'RST',6:'SCL',8:'SDA',10:G,12:V},False)
if NAME=='W72': [P['J1'][8].pop(k) for k in('6','8')]   # no I2C on this one
if NAME!='KEYPAD': part('H1','HSM:MountingHole','M2.5','MountingHole:MountingHole_2.7mm_M2.5','','',36.5,21.5,0,{},False)
def tp(ref,name,x,y,net): part(ref,'HSM:TESTPAD',name,TPS,'','',x,y,0,{1:net},False)
if NAME=='TPM32':
    # 32-pad 5 x 5 mm TPM layout: Infineon SLB 9672 and 9678, SEALSQ QVault TPM 185 and QS7001. JP1 open: Infineon wants pad 6 floating
    part('U1','HSM5A:TPM32','TPM, 32 PADS','Package_DFN_QFN:QFN-32-1EP_5x5mm_P0.5mm_EP3.45x3.45mm','','',22.0,14.0,0,
      {1:V,2:G,3:'T3',4:'T4',6:'SEL',7:'T7',8:V,9:G,10:'T10',11:'T11',12:'T12',13:'T13',14:V,15:'T15',16:G,17:'RST',18:'IRQ',19:'SCK',20:'CS',21:'MOSI',22:V,23:G,24:'MISO',27:'T27',28:'T28',29:'SDA',30:'SCL',32:G,33:G},False)
    c('C1','100nF',17.0,16.6,180,V); c('C2','100nF',17.0,11.2,180,V); c('C3','100nF',23.25,8.6,270,V); c('C4','100nF',27.0,14.8,0,V); c('C5','10uF',29.0,4.0,0,V)
    r('R1','10k',30.6,11.4,0,V,'IRQ'); r('R2','10k',30.6,13.0,0,V,'CS'); r('R3','4.7k',12.6,12.6,180,'SEL','SELG')
    part('JP1','Jumper:SolderJumper_2_Open','PAD 6 TO GND','Jumper:SolderJumper-2_P1.3mm_Open_RoundedPad1.0x1.5mm','','',8.6,12.6,0,{1:G,2:'SELG'},False)
    for i,n in enumerate((3,4,7)): tp(f'TP{i+1}',f'PAD {n}',2.4,20.0-i*2.6,f'T{n}')
    for i,n in enumerate((28,27)): tp(f'TP{i+4}',f'PAD {n}',22.0+i*2.6,22.4,f'T{n}')
    for i,n in enumerate((10,11,12,13,15)): tp(f'TP{i+6}',f'PAD {n}',37.4,14.6-i*2.6,f'T{n}')
if NAME=='W72':
    v={k:V for k in(4,6,15,21,29,34)}
    part('U1','HSM:MCXW727','MCXW727AMFTBR','hsm:NXP_SOT619-17_HVQFN48','MCXW727AMFTBR','',19.5,14.5,0,{**v,1:'MISO',46:'CS',48:'SCK',47:'MOSI',10:'BOOT',43:'IRQ',23:'RST',8:'SWDIO',9:'SWCLK',25:'TAMP',24:'NMI',16:'CORE',41:'CORE',22:'SYS',32:'XTAL',33:'EXTAL',19:G,49:G})
    c('C1','100nF',12.4,16.6,180,V); c('C2','100nF',12.4,14.8,180,V); c('C3','4.7uF',17.6,8.4,270,V); c('C4','1uF',22.4,8.4,270,V); c('C5','100nF',27.0,13.2,0,V); c('C6','100nF',27.0,15.6,0,V)
    c('C7','4.7uF',19.0,8.4,270,'CORE'); c('C8','1uF',20.4,20.6,90,'CORE'); c('C9','100nF',19.0,20.6,90,'CORE'); c('C10','4.7uF',23.9,8.4,270,'SYS'); c('C11','10uF',29.0,4.0,0,V)
    r('R1','10k',31.0,8.6,0,V,'NMI'); r('R2','4.7k',8.0,12.0,0,'BOOT',G); r('R3','10k',27.0,20.0,0,V,'IRQ'); r('R4','10k',7.4,17.4,0,V,'CS')
    part('Y1','wazombi:Crystal_GND24_Small','32MHz (not fitted)','Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm','','',31.6,14.8,90,{1:'XTAL',2:G,3:'EXTAL',4:G},False)
    part('JP1','Jumper:SolderJumper_2_Open','BOOT LOADER','Jumper:SolderJumper-2_P1.3mm_Open_RoundedPad1.0x1.5mm','','',4.6,12.0,0,{1:V,2:'BOOT'},False)
    part('J2','Connector:Conn_01x05_Pin','DEBUG','Connector_PinHeader_2.54mm:PinHeader_1x05_P2.54mm_Vertical','','',2.0,22.6,90,{1:V,2:'SWDIO',3:'SWCLK',4:'RST',5:G},False)
    tp('TP1','TAMPER',37.4,8.0,'TAMP')
if NAME=='BLANK':
    # every socket line on a labelled hole, an 8-leg chip position with its legs on holes, and a grid of loose holes
    for i,n in enumerate(('CS','MOSI','MISO','SCK','IRQ','RST','SCL','SDA',V,G)): tp(f'TP{i+1}',n.strip('+'),3.2+i*2.54,8.6,n)
    part('U1','HSM5A:SOIC8_ANY','8 LEGS','Package_SO:SOIC-8_5.3x5.3mm_P1.27mm','','',12.0,17.0,0,{i:f'L{i}' for i in range(1,9)},False)
    for i in range(4): tp(f'TP{11+i}',f'LEG {i+1}',4.6,20.8-i*2.54,f'L{i+1}'); tp(f'TP{15+i}',f'LEG {8-i}',19.4,20.8-i*2.54,f'L{8-i}')
    c('C1','100nF',29.8,6.4,0,V); c('C2','10uF',30.0,4.0,0,V)
    for i in range(5):
        for j in range(5 if i<4 else 4): part(f'TP{20+i*5+j}','HSM:TESTPAD','.',TPS,'','',23.6+i*2.54,(11.4 if i<4 else 8.86)+j*2.54,0,{},False)
BACK=()
if NAME=='KEYPAD':
    # front panel: 20 keys and APPROVE on plug-in sockets for MX keyboard switches, screen, two lights. The ribbon cable plugs in at the back
    W,H=100.0,114.0; BACK=('J1',); HOLES=((3.6,110.4),(96.4,110.4),(21.425,21.625),(78.575,21.625),(21.425,59.725),(78.575,59.725))
    CABLE={1:V,2:G,3:'SCR_SCL',4:G,5:'SCR_SDA',6:G,7:'LED',8:G,9:'BTN_OK',10:G,11:'ROW1',12:'ROW2',13:'ROW3',14:'ROW4',15:'K1A',16:'K1B',17:'K2A',18:'K2B',19:'K3A'}
    part('J1','Connector_Generic:Conn_02x10_Odd_Even','TO MAIN BOARD','Connector_IDC:IDC-Header_2x10_P2.54mm_Vertical','','',64.0,104.0,90,CABLE,False)
    KEYS=('0 A B C ENTER','1 2 3 D DOWN','4 5 6 E UP','7 8 9 F BACK'); LINES=('K1A','K1B','K2A','K2B','K3A'); MX='hsm:SW_Hotswap_Kailh_MX_1.00u'
    for j,t in enumerate(KEYS):
        for i,k in enumerate(t.split()): part(f'SW{1+j*5+i}','Switch:SW_Push',k,MX,'','',11.9+19.05*i,12.1+19.05*j,0,{1:LINES[i],2:f'ROW{j+1}'},False)
    part('SW21','Switch:SW_Push','APPROVE',MX,'','',88.1,90.0,0,{1:'BTN_OK',2:G},False)
    part('J2','Connector:Conn_01x04_Pin','SCREEN','Connector_PinSocket_2.54mm:PinSocket_1x04_P2.54mm_Vertical','','',21.89,110.8,90,{1:'SCR_P1',2:'SCR_P2',3:'SCR_SCL',4:'SCR_SDA'},False)
    JP='Jumper:SolderJumper-3_P1.3mm_Bridged12_RoundedPad1.0x1.5mm'
    part('JP1','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',36.0,110.8,0,{1:G,2:'SCR_P1',3:V},False); part('JP2','Jumper:SolderJumper_3_Bridged12','GND FIRST',JP,'','',36.0,107.6,0,{1:V,2:'SCR_P2',3:G},False)
    RT='Resistor_THT:R_Axial_DIN0204_L3.6mm_D1.6mm_P7.62mm_Horizontal'; L3='LED_THT:LED_D3.0mm'
    part('D1','Device:LED','GREEN',L3,'','',52.0,88.0,0,{1:'LG',2:V},False); part('D2','Device:LED','RED',L3,'','',62.0,88.0,0,{1:G,2:'LR'},False)
    part('R1','Device:R','1k',RT,'','',49.5,93.0,0,{1:'LG',2:'LED'},False); part('R2','Device:R','1k',RT,'','',60.5,93.0,0,{1:'LR',2:'LED'},False)
    for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M2.5','MountingHole:MountingHole_2.7mm_M2.5','','',x,y,0,{},False)
