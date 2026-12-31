"""Key board for version 5c "Large": 21 switches, one light and one 12-pin row. Seen from the front, y up."""
import design5 as d5
from design5 import G,part
P=d5.P; P.clear(); NAME='HSM5c-keys'; V='+3V3'; W,H=100.0,98.0
MX='Button_Switch_Keyboard:SW_Cherry_MX_1.00u_PCB'
KEYPINS={1:'KEY_LED',2:'K1A',3:'K1B',4:'K2A',5:'K2B',6:'K3A',7:'ROW1',8:'ROW2',9:'ROW3',10:'ROW4',11:'BTN_OK',12:G}   # same order as J7 on the main board
KEYS=('0 A B C ENTER','1 2 3 D DOWN','4 5 6 E UP','7 8 9 F BACK'); LINES=('K1A','K1B','K2A','K2B','K3A')
CX=lambda i:11.9+19.05*i
CY=lambda j:11.0+19.05*j
def key(ref,name,x,y,n): part(ref,'Switch:SW_Push',name,MX,'','',round(x+2.54,3),round(y+5.08,3),0,n,False)
for j,t in enumerate(KEYS):
    for i,k in enumerate(t.split()): key(f'SW{11+j*5+i}',k,CX(i),CY(j),{1:LINES[i],2:f'ROW{j+1}'})
key('SW31','APPROVE',CX(3),CY(4),{1:'BTN_OK',2:G})
part('D1','Device:LED','APPROVE light','LED_THT:LED_D3.0mm','','',54.6,86.0,90,{1:G,2:'KEY_LED'},False)   # hand-fitted 3 mm light, red, yellow or green. Its resistor is on the main board
# The main board sits behind, 11 mm away, with its lower left corner at MX0,MY0: header pins and the two top screw holes line up with it
MX0,MY0=7.5,90.8
part('J1','Connector_Generic:Conn_01x12','TO MAIN BOARD J7','Connector_PinHeader_2.54mm:PinHeader_1x12_P2.54mm_Vertical','','',MX0+9.0,MY0+2.6,90,KEYPINS,False)
HOLES=((MX0+3.2,MY0+3.2),(MX0+81.8,MY0+3.2),(21.425,20.525),(78.575,20.525),(21.425,58.625),(78.575,58.625))
for i,(x,y) in enumerate(HOLES): part(f'H{i+1}','HSM:MountingHole','M2.5','MountingHole:MountingHole_2.7mm_M2.5','','',x,y,0,{},False)
