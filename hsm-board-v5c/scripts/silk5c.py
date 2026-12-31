# labels
BS=pcbnew.B_SilkS
for f in b.GetFootprints():
    f.Reference().SetVisible(False)
    if f.GetReference() in('J9','J10'): [f.Delete(z) for z in list(f.GraphicalItems()) if z.GetLayer()==pcbnew.F_SilkS]
for t,x,y,s in(('PC',80.8,40.7,.8),('SERIAL USB',6.4,26.3,.8),('CR2032, + UP',19.0,25.2,.8),('BACKUP A',35.2,23.9,.7),('BACKUP B',35.2,33.8,.7),('64 MB',48.0,24.2,.7),('W72',52.6,15.2,.8),('SE052F',63.6,19.7,.7),('BOOT',78.0,42.3,.7),
 ('W72 POWER',67.2,11.15,.7),('LOADER',44.5,9.05,.7),('1.8V',72.3,14.0,.7),('1.1V',72.3,7.7,.7),('3V3',80.6,15.0,.7),('GND',80.6,8.6,.7),('CASE',5.0,11.8,.7),('GND',7.9,11.8,.7),('GREEN',68.0,27.1,.7),('RED',72.4,27.1,.7),('SCREEN: GND FIRST',34.8,43.6,.7)): st(t,x,y,s)
KN=('GND','1A','1B','2A','2B','3A','R1','R2','R3','R4','OK','GND')
for i,t in enumerate(KN): st(t,9.0+2.54*i,5.0,.7); st(t,9.0+2.54*i,5.0,.8,0,BS)
for i,t in enumerate(('3V3','DIO','CLK','RST','GND')): st(t,78.4,13.8-2.54*i,.7)
for i,t in enumerate(('3V3','DIO','CLK','RST','SWO','GND')):
    if t: st(t,round(P['J2'][5],2)+2.54*i,47.2,.7)
for i,t in enumerate(('CS','CLK','MISO','MOSI','RDY','GND')): st(t,33.4+2.54*i,11.3,.7)
for i,t in enumerate(('SDA','SCL','GND')): st(t,57.4+2.54*i,18.35,.7)
st('DIY HSM v5c LARGE',42.5,26.0,2.0,0,BS); st('MAIN BOARD, UNTESTED DESIGN',42.5,22.6,1.1,0,BS); st('KEYS',23.0,7.2,1.0,0,BS)
