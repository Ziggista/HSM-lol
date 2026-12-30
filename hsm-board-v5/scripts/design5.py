"""Version 5 parts, nets and positions: the one list that the schematic, board, BOM and checks are made from.
Positions are in mm from the lower left corner of the board, y up; angle as KiCad shows it."""
V='+3V3'; G='GND'
R0='Resistor_SMD:R_0402_1005Metric'; C0='Capacitor_SMD:C_0402_1005Metric'; C6='Capacitor_SMD:C_0603_1608Metric'
SO='Package_SO:SOIC-8_3.9x4.9mm_P1.27mm'; LD='LED_SMD:LED_0603_1608Metric'; BT='hsm:SW_Push_1P1T_NO_CK_KMR2'; TP='TestPoint:TestPoint_THTPad_D1.5mm_Drill0.7mm'
MCU={1:V,2:'CASE',5:'OSC_IN',6:'OSC_OUT',7:'NRST',8:'A_CS',9:'BTN_OK',10:'A_MISO',11:'A_MOSI',12:G,13:V,15:'BTN_NEXT',16:'LED_G',17:'LED_R',18:G,19:V,
 20:'SCR_CS',21:'SCR_SCK',22:'SCR_DC',23:'SCR_MOSI',24:'SCR_RST',25:'SCR_BL',27:'A_SCK',28:'VLX',29:V,30:G,31:'VDD11',32:G,33:V,34:'SE_SCL',35:'SE_SDA',37:'SE_RST',
 44:'USB_DM',45:'USB_DP',46:'SWDIO',47:G,48:V,49:'SWCLK',51:'B_SCK',52:'B_MISO',53:'B_MOSI',54:'B_CS',55:'SWO',60:'BOOT0',62:'VDD11',63:G,64:V}
P={}   # ref: (symbol, value, footprint, maker part, JLCPCB part, x, y, angle, {pin: net}, bom?)
def part(ref,sym,val,fp,mpn,lcsc,x,y,rot,nets,bom=True): P[ref]=(sym,val,fp,mpn,lcsc,x,y,rot,{str(k):v for k,v in nets.items()},bom)
def r(ref,val,x,y,rot,a,b,m={'10k':('0402WGF1002TCE','C25744'),'4.7k':('0402WGF4701TCE','C25900'),'5.1k':('RC0402FR-075K1L','C25905'),'1k':('0402WGF1001TCE','C11702'),'22R':('0402WGF220JTCE','C25092')}): part(ref,'Device:R',val,R0,*m[val],x,y,rot,{1:a,2:b})
def c(ref,val,x,y,rot,a,m={'100nF':('CL05B104KA5NNNC','C1525',C0),'1uF':('CL05A105KA5NQNC','C52923',C0),'4.7uF':('CL05A475MP5NRNC','C23733',C0),'12pF':('0402CG120J500NT','C1547',C0),'22nF':('0402B223K500NT','C1532',C0),'10uF':('CL10A106KP8NNNC','C19702',C6),'2.2uF':('CL10A225KO8NNNC','C23630',C6)}): q=m[val]; part(ref,'Device:C',val,q[2],q[0],q[1],x,y,rot,{1:a,2:G})
MX,MY=37.05,25.05
part('U1','MCU_ST_STM32U5:STM32U5A5RJTxQ','STM32U5A5RJT6Q','Package_QFP:LQFP-64_10x10mm_P0.5mm','STM32U5A5RJT6Q','C22452348',MX,MY,0,MCU)
# chip supplies
c('C1','10uF',30.6,33.4,0,V)
c('C2','100nF',34.05,17.75,180,V); c('C3','100nF',45.0,20.85,0,V); c('C4','100nF',33.3,32.35,0,V); c('C5','100nF',45.0,29.35,0,V)
c('C6','100nF',29.4,29.3,180,V); c('C7','1uF',27.2,22.7,180,V); c('C8','100nF',29.4,22.7,180,V)
c('C9','12pF',27.7,29.35,90,'OSC_IN'); c('C10','12pF',25.5,23.85,270,'OSC_OUT'); c('C13','100nF',29.55,24.7,270,'NRST')
c('C15','10uF',39.3,16.85,270,V); c('C11','2.2uF',41.05,16.85,270,'VDD11'); c('C12','2.2uF',34.95,33.6,90,'VDD11')
part('L1','Device:L','2.2uH','Inductor_SMD:L_Murata_DFE201610P','DFE201612P-2R2M=P2','C79317',39.0,14.2,0,{1:'VLX',2:'VDD11'})
part('Y1','wazombi:Crystal_GND24_Small','16MHz','Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm','X322516MLB4SI','C13738',26.6,26.6,0,{1:'OSC_OUT',2:G,3:'OSC_IN',4:G})
r('R10','10k',47.0,33.2,90,'BOOT0',G); part('SW1','Switch:SW_Push','BOOT',BT,'KMR241G LFS','C221682',50.4,31.9,0,{1:V,2:'BOOT0'})
part('J2','Connector:Conn_01x06_Pin','SWD','Connector_PinHeader_2.54mm:PinHeader_1x06_P2.54mm_Vertical','','',40.6,36.1,90,{1:V,2:'SWDIO',3:'SWCLK',4:'NRST',5:'SWO',6:G},False)
# USB and 3.3 V
part('J1','Connector:USB_C_Receptacle_USB2.0_14P','TYPE-C-31-M-12','Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12','TYPE-C-31-M-12','C165948',60.0,26.17,90,{'A1':G,'A12':G,'B1':G,'B12':G,'S1':G,'A4':'VBUS_USB','A9':'VBUS_USB','B4':'VBUS_USB','B9':'VBUS_USB','A5':'CC1','B5':'CC2','A6':'USB_DP','B6':'USB_DP','A7':'USB_DM','B7':'USB_DM'})
part('U5','HSM:USBLC6-2SC6','USBLC6-2SC6','Package_TO_SOT_SMD:SOT-23-6','USBLC6-2SC6','C7519',52.54,25.83,0,{1:'USB_DP',2:G,3:'USB_DM',4:'USB_DM',5:'VBUS_USB',6:'USB_DP'})
r('R52','5.1k',50.3,28.7,180,'CC2',G); r('R53','5.1k',50.3,22.6,180,'CC1',G)
part('F1','Device:Polyfuse','500mA','Resistor_SMD:R_0805_2012Metric','SMD0805-050','C66452',55.4,18.9,0,{1:'VBUS_USB',2:'VBUS'})
part('U2','Regulator_Linear:AP2112K-3.3','AP2112K-3.3','Package_TO_SOT_SMD:SOT-23-5','AP2112K-3.3TRG1','C51118',57.4,14.7,270,{1:'VBUS',2:G,3:'VBUS',5:V})
c('C42','4.7uF',60.2,16.9,0,'VBUS'); c('C14','10uF',59.6,11.6,0,V)
# storage, copies A and B
for u,k,y,rs,cc in(('U3','A',22.4,('R55','R56','R57'),'C43'),('U4','B',30.4,('R58','R59','R60'),'C44')):
    part(u,'HSM:M95P08-IXMN','M95P08-IXMNT/E',SO,'M95P08-IXMNT/E','C22396240',13.1,y,0,{1:k+'_CS',2:k+'_MISO',3:u+'_W',4:G,5:k+'_MOSI',6:k+'_SCK',7:u+'_HOLD',8:V})
    r(rs[0],'10k',8.0,y+1.9,90,V,k+'_CS'); r(rs[1],'10k',8.0,y-.6,90,V,u+'_W'); r(rs[2],'10k',17.9,y+.2,270,V,u+'_HOLD'); c(cc,'100nF',17.9,y+2.3,90,V)
# secure chip
part('U6','HSM:SE052F','SE052F2HN2/Z019HJ','hsm:NXP_SOT917-7_HVQFN20','SE052F2HN2/Z019HJ','C22461249',48.8,9.4,90,{10:'SE_SCL',11:'SE_SDA',12:V,14:'SE_RST',15:'SE_VDD',18:'SE_VDD',19:G,21:G})
r('R63','4.7k',51.5,13.7,180,V,'SE_SDA'); r('R64','4.7k',54.3,11.1,180,V,'SE_SCL'); r('R65','10k',46.7,13.3,0,'SE_VDD','SE_RST'); c('C45','22nF',49.3,13.12,90,V); c('C46','22nF',44.72,10.8,180,'SE_VDD')
# lights and buttons, where the case has its openings
r('R61','1k',25.65,21.0,180,'LED_G','LED_G_K'); r('R62','1k',25.65,19.3,180,'LED_R','LED_R_K')
part('D1','Device:LED','GREEN',LD,'KT-0603G','C12624',23.1,21.0,180,{1:'LED_G_K',2:V}); part('D2','Device:LED','RED',LD,'KT-0603R','C2286',23.1,19.3,180,{1:'LED_R_K',2:V})
part('SW3','Switch:SW_Push','APPROVE',BT,'KMR241G LFS','C221682',3.5,26.4,90,{1:'BTN_OK',2:G}); part('SW4','Switch:SW_Push','NEXT',BT,'KMR241G LFS','C221682',3.1,20.1,90,{1:'BTN_NEXT',2:G})
# optional screen
part('J5','HSM:SCREEN_FPC8','503480-0800','hsm:Molex_503480-0800','5034800800','C293338',15.55,9.8,90,{1:'SCR_LED',2:G,3:'SCR_RST',4:'SCR_DC',5:'SCR_MOSI',6:'SCR_SCK',7:V,8:'SCR_CS',9:G})
part('Q1','HSM:PMOS_SOT23','AO3401A','Package_TO_SOT_SMD:SOT-23','AO3401A','C15127',9.0,6.7,180,{1:'SCR_BL',2:V,3:'SCR_BLP'})
r('R80','10k',10.0,9.1,0,V,'SCR_BL'); r('R81','22R',12.5,4.7,0,'SCR_BLP','SCR_LED'); c('C80','1uF',11.2,12.4,90,V)
# case switch
part('TP1','HSM:TESTPAD','CASE SWITCH',TP,'','',22.6,35.4,0,{1:'CASE'},False); part('TP2','HSM:TESTPAD','CASE GND',TP,'','',25.14,35.4,0,{1:G},False)
for i,(x,y) in enumerate(((2.3,35.7),(2.3,2.3),(61.5,35.7),(61.5,2.3))): part(f'H{i+1}','HSM:MountingHole','M2','MountingHole:MountingHole_2.2mm_M2','','',x,y,0,{},False)
SCREEN={'J5','Q1','R80','R81','C80','SW4'}
