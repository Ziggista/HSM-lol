"""Board family 6, "Large" on the STM32H7S3V8T6: parts, nets and positions, seen from the top, y up. Every chip is on the top side.
Starts from version 5c's list and changes the main chip, its supplies and crystal, adds the memory chip, and moves what is in the way.
Pins checked against ST's own pin data (STM32H7S3V8Tx.xml) and data sheet DS14359 rev 7."""
import design5c as d
from design5c import P,V,G,part,r,c,mv,tp,C0,R0
W,H=90.0,50.0; SX=5.0; DY=2.0            # 5 mm wider, 2 mm taller than 5c. The right-hand group moves by SX, the top edge's parts by DY
MX,MY=61.0,34.5                          # centre of the main chip
C6='Capacitor_SMD:C_0603_1608Metric'
MCU={1:'VBAT',2:'CASE',3:'LSE_IN',4:'LSE_OUT',5:'OSC_IN',6:'OSC_OUT',7:'NRST',8:G,9:V,
 10:'COL1',11:'COL2',12:G,13:G,14:V,15:V,16:'COL3',17:'ROW1',18:'ROW2',19:'ROW3',20:G,          # no analogue use, so VDDA and VREF+ sit on 3.3 V
 21:'F_CS',22:'F_SCK',23:V,24:'F_MISO',25:'F_MOSI',                                              # 64 MB flash, SPI1
 26:'ROW4',27:'BTN_OK',28:'SE_RST',
 30:V,31:G,32:'M_D4',33:'M_D2',34:'M_D3',35:G,36:V,38:'M_CLK',39:'M_D5',40:'M_D0',41:G,42:V,43:'M_D6',44:'M_DQS',45:'M_D7',46:'M_D1',47:G,48:V,49:'M_CS',   # memory chip, XSPI port 1
 50:'SE_SCL',51:'SE_SDA',52:'A_CS',53:'A_SCK',54:'A_MISO',55:'A_MOSI',                           # I2C2, SPI2
 56:'VCORE',57:G,58:V,59:'W_IRQ',60:'SER_TX',61:'SER_RX',62:'W_RST',63:'AP_LIT',                 # drive W_RST low or let it float, never high
 64:'SWDIO',65:'SWCLK',66:'B_CS',67:'VCORE',68:G,69:V,70:'B_SCK',71:'B_MISO',72:'B_MOSI',        # SPI3
 77:V,78:V,79:G,80:'USB_DM',81:'USB_DP',82:'VCORE',83:'W_BOOT',85:V,                             # 82 is DVDD, the USB port's core supply
 86:'W_CS',87:'W_SCK',88:'W_MISO',89:'W_MOSI',90:'BOOT0',91:'SWO',92:'SET7',93:'LED',            # W72 on SPI5
 94:'VCORE',95:G,96:V,97:'SCR_SCL',98:'SCR_SDA',99:'W72_EN',100:'BK_W'}                          # 99 and 100 only read the switches
FREE={29:'PO1',37:'PO5',73:'PM0',74:'PM1',75:'PM2',76:'PM3',84:'PM9'}                            # PO1 and PO5 belong to the memory port
assert set(MCU)|set(FREE)==set(range(1,101)) and not set(MCU)&set(FREE)
for k in ('U1','U2','L1','C1','C2','C3','C4','C5','C7','C8','C11','C12','C14','C15','C42','J10'): del P[k]
part('U1','MCU_ST_STM32H7:STM32H7S3V8Tx','STM32H7S3V8T6','Package_QFP:LQFP-100_14x14mm_P0.5mm','STM32H7S3V8T6','C28314555',MX,MY,0,MCU)
def sh(refs,dx=0,dy=0):
    for k in refs.split(): mv(k,round(P[k][5]+dx,3),round(P[k][6]+dy,3))
sh('J3 JP1 JP2 R71 R72 J11',0,DY); sh('H3',0,DY); mv('H4',W-3.2,H-3.2)
sh('J1 U5 R52 R53 F1',SX); sh('U6 R63 R64 R65 C45 C46',SX,1.0); sh('J11',-.75,.15); mv('J2',63.4,46.95)
mv('SW1',76.6,42.0); mv('R10',81.3,42.0,90)
mv('D1',74.2,27.4); mv('R41',73.8,25.6); mv('D2',78.0,27.4); mv('R42',77.8,25.6)
# main crystal, 24 MHz: ST's USB code expects it. 9 pF type, because the chip's oscillator can't be sure to start a 20 pF one
y=P['Y1']; P['Y1']=(*y[:1],'24MHz',y[2],'X322524MLB4SI','C5210646',48.2,38.3,*y[7:]); mv('C9',49.3,41.05); mv('C10',47.1,35.55)
mv('Y2',48.6,43.2); mv('C47',46.0,43.3); mv('C48',51.2,43.3)
# main chip's supplies. ST's AN5935 rev 3, table 4: 100 nF at each VDD, one 4.7 uF or more, 1 uF and 100 nF at VDDA, VBAT and VDD33USB, 1 uF and three 100 nF for the memory port
mv('C6',52.35,42.35,90); c('C86','1uF',45.1,40.4,90,'VBAT'); mv('C13',51.35,37.3,180)
c('C8','100nF',51.35,36.3,180,V); c('C5','100nF',51.35,34.1,180,V); c('C7','1uF',51.35,33.1,180,V); c('C2','100nF',51.35,29.5,180,V)
for ref,x in(('C16',57.0),('C17',60.0),('C18',63.0),('C19',66.0)): c(ref,'100nF',x,24.85,270,V)
c('C32','1uF',55.9,24.85,270,V)
c('C11','2.2uF',71.25,30.6,0,'VCORE'); c('C3','100nF',70.75,32.1,0,V); c('C12','2.2uF',71.25,36.2,0,'VCORE'); c('C4','100nF',70.75,37.6,0,V)
c('C33','100nF',66.2,44.14,90,V); c('C34','1uF',67.2,44.14,90,V); c('C35','100nF',63.75,44.14,90,'VCORE'); c('C36','100nF',62.5,44.14,90,V)
c('C37','2.2uF',58.25,44.75,90,'VCORE'); c('C38','100nF',56.8,44.14,90,V); c('C1','10uF',53.6,44.55,90,V)
# 8 MB memory chip, HyperBus type, which JLCPCB stocks. The symbol keeps the name of the APS6408L it replaced, which has the same balls. Upside down, so its data balls face the main chip. Its reset follows the main chip's, so both always start in the same mode
part('U13','HSM6:APS6408L-3OBM-BA','S27KL0642DPBHI023','Package_BGA:BGA-24_6x8mm_Layout5x5_P1.0mm','S27KL0642DPBHI023','C17640742',61.5,18.9,180,
 {'D3':'M_D0','D2':'M_D1','C4':'M_D2','D4':'M_D3','D5':'M_D4','E3':'M_D5','E2':'M_D6','E1':'M_D7','C3':'M_DQS','B2':'M_CLK','A3':'M_CS','A4':'NRST','B4':V,'D1':V,'E4':V,'B3':G,'C1':G,'E5':G})
c('C39','1uF',56.5,17.9,180,V); c('C40','100nF',56.5,16.8,180,V); c('C41','100nF',66.5,19.9,0,V); r('R66','10k',66.5,16.9,0,'M_CS',V)
# backup chips: 4 MB in place of 1 MB, same pads and pins, so each also holds a copy of the firmware. The symbol keeps the small chip's name
for k in('U3','U4'): u=P[k]; P[k]=(u[0],'M95P32-IXMNT/E',u[2],'M95P32-IXMNT/E','C5267629',*u[5:])
# 64 MB flash on plain SPI. Its two spare data pins are held high through resistors
u=P['U7']; P['U7']=(*u[:8],{'1':'F_CS','2':'F_MISO','3':'F_IO2','4':G,'5':'F_MOSI','6':'F_SCK','7':'F_IO3','8':V,'9':G},u[9])
r('R67','10k',53.0,20.6,90,V,'F_IO3'); r('R68','10k',53.0,17.6,90,V,'F_IO2')
# 3.3 V, 2 A switching regulator. 100k and 22k give 0.6 x (1 + 100/22) = 3.33 V
FB={'100k':('0402WGF1003TCE','C25741'),'22k':('0402WGF2202TCE','C25768')}
part('U2','HSM6:TLV62569DBV','TLV62569DBVR','Package_TO_SOT_SMD:SOT-23-5','TLV62569DBVR','C141836',83.0,22.3,180,{1:'VBUS',2:G,3:'SW33',4:'VBUS',5:'FB33'})
part('L1','Device:L','2.2uH','Inductor_SMD:L_Sunlord_SWPA3015S','SWPA3015S2R2MT','C43389',87.0,23.2,0,{1:'SW33',2:V})
c('C42','10uF',83.0,24.9,0,'VBUS')
c('C14','10uF',87.0,20.6,180,V); c('C15','10uF',87.0,19.1,180,V)
r('R61','100k',83.2,20.0,180,V,'FB33',FB); r('R62','22k',79.9,21.3,180,'FB33',G,FB)
# lights expander: only the 8 debug lights now. The main chip reads the switches and works the APPROVE lights itself, so a bad screen module can't
q=P['U12']; P['U12']=(*q[:8],{a:n for a,n in q[8].items() if a not in('13','14','15','17','18')},q[9])
part('J10','Connector:Conn_01x05_Pin','SE052F WIRES','Connector_PinHeader_2.54mm:PinHeader_1x05_P2.54mm_Vertical','','',86.8,15.6,0,{1:V,2:'SE_SDA',3:'SE_SCL',4:G,5:'SPARE'},False)
HOLES=((3.2,3.2),(81.8,3.2),(3.2,H-3.2),(W-3.2,H-3.2))    # the two lower ones meet the key board's spacers
ISLAND=d.ISLAND
q=P['U8']; P['U8']=('HSM6:CH340C',*q[1:])
