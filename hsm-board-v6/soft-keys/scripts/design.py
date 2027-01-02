"""Soft-click key board: 21 tact switches, one light, one flat cable connector and the old 12-hole row. Millimetres from the lower left corner, y up, seen from the front.
It is as wide as the main board and keeps the same screw holes, cable connector and pin row at its top edge, so it goes where rev C's key board went."""
P={}; G='GND'; V='+3V3'; NAME='HSM6-soft-keys'; W,H=90.0,88.0
def part(ref,sym,val,fp,mpn,lcsc,x,y,rot,nets,bom=True): P[ref]=(sym,val,fp,mpn,lcsc,x,y,rot,{str(k):n for k,n in nets.items()},bom)
KEYPINS={1:'KEY_LED',2:'K1A',3:'K1B',4:'K2A',5:'K2B',6:'K3A',7:'ROW1',8:'ROW2',9:'ROW3',10:'ROW4',11:'BTN_OK',12:G}   # same order as J7 on the main board
KEYS=('0 A B C ENTER','1 2 3 D DOWN','4 5 6 E UP','7 8 9 F BACK'); LINES=('K1A','K1B','K2A','K2B','K3A')
CX=lambda i:12.0+16.5*i
CY=lambda j:9.0+16.0*j
SW='hsm:XKB_TS-1103ST'; MPN='TS-1103ST-B-B'; LCSC='C561240'
# The legs stick out past the body on two sides. Every second switch is turned a quarter, so legs never face legs.
turned=lambda i,j:(i+j)%2
def key(ref,name,x,y,rot,n): part(ref,'Switch:SW_Push',name,SW,MPN,LCSC,x,y,rot,n)
for j,t in enumerate(KEYS):
    for i,k in enumerate(t.split()): key(f'SW{11+j*5+i}',k,CX(i),CY(j),90*turned(i,j),{1:LINES[i],2:f'ROW{j+1}'})
key('SW31','APPROVE',CX(3),H-10.5,0,{1:'BTN_OK',2:G})
part('D1','Device:LED','APPROVE light','LED_SMD:LED_0603_1608Metric','KT-0603R','C2286',74.5,H-10.5,0,{1:G,2:'KEY_LED'})   # its resistor is on the main board
part('J1','Connector_Generic:Conn_01x12','TO MAIN BOARD J7','Connector_PinHeader_2.54mm:PinHeader_1x12_P2.54mm_Vertical','','',9.0,H-4.6,90,KEYPINS,False)
J2=(45.7,H-6.95)   # turned half round, so pin 1 of the cable is pin 12 of the row
part('J2','Connector_Generic:Conn_01x12','CABLE TO MAIN BOARD','Connector_FFC-FPC:Hirose_FH12-12S-0.5SH_1x12-1MP_P0.50mm_Horizontal','FH12-12S-0.5SH(55)','C88360',*J2,180,{13-i:n for i,n in KEYPINS.items()})
HOLES=((3.2,H-4),(81.8,H-4),(20.25,17),(69.75,17),(20.25,49),(69.75,49),(3.1,2.9),(86.9,2.9),(36.75,33))   # the first two join the main board. The other seven carry standoffs from a case floor, like a PC motherboard
for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M2.5','hsm:Hole_M2.5','','',x,y,0,{},False)
