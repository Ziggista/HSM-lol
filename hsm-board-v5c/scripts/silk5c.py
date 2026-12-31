# labels
BS=pcbnew.B_SilkS
for f in b.GetFootprints():
    f.Reference().SetVisible(False)
    if f.GetReference() in('J7','J9','J10','J11'): [f.Delete(z) for z in list(f.GraphicalItems()) if z.GetLayer()==pcbnew.F_SilkS]
for t,x,y,s in(('PC',80.8,40.7,.8),('SERIAL USB',6.4,26.3,.8),('CR2032',3.2,31.2,.7),('+ UP',3.2,29.9,.7),('BACKUP A',35.2,23.9,.7),('BACKUP B',35.2,33.8,.7),('64 MB',48.0,24.2,.7),('W72',52.0,13.4,.7),('SE052F',63.6,19.7,.7),('BOOT',78.0,42.3,.7),
 ('LOADER',44.5,9.05,.7),('1.8V',72.3,14.0,.7),('1.1V',72.3,7.7,.7),('3V3',80.6,15.0,.7),('GND',80.6,8.6,.7),('CASE SWITCH',55.6,43.7,.7),('RESET',4.2,12.6,.7),('GREEN',68.0,27.1,.7),('RED',72.4,27.1,.7),('SCREEN: GND FIRST',34.8,43.6,.7),('APPROVE',8.8,13.35,.7),('W72',69.2,7.2,.7),('ON',69.2,3.4,.7)): st(t,x,y,s)
KN=('LT','1A','1B','2A','2B','3A','R1','R2','R3','R4','OK','GND')
for i,t in enumerate(KN): st(t,9.0+2.54*i,1.0,.7); st(t,9.0+2.54*i,5.0,.8,0,BS)
for i,t in enumerate(('3V3','DIO','CLK','RST','GND')): st(t,78.4,13.8-2.54*i,.7)
for i,t in enumerate(('3V3','DIO','CLK','RST','SWO','GND')):
    if t: st(t,round(P['J2'][5],2)+2.54*i,47.2,.7)
for i,t in enumerate(('CS','CLK','MISO','MOSI','RDY','GND')): st(t,33.4+2.54*i,14.45 if i<5 else 11.2,.7)
for i,t in enumerate(('3V3','SDA','SCL','GND','EN')): st(t,53.25+2.54*i,18.7,.7)
st('DIY HSM v5c LARGE  REV C',42.5,26.0,2.0,0,BS); st('SERIAL NO: ______________',42.5,31.0,1.4,0,BS); st('BUILD Zig1',42.5,33.6,1.4,0,BS); st('LIGHTS 0-7: DEBUG, SET BY FIRMWARE',30.0,16.4,1.0,0,BS); st('MAIN BOARD, UNTESTED DESIGN',42.5,22.6,1.1,0,BS); st('KEYS',23.0,7.2,1.0,0,BS)
for i in range(8): st(str(i),round(30.6+1.6*i,2),11.35,.7)
st('SWITCHES 1-4 KEY BOARD  5 ZEROISE ARM  6 W72 POWER  7 SPARE  8 LOCK BACKUPS',42.5,19.8,.9,0,BS)
