# labels. Positions are seen from the back, like everything else; front labels use FS
FS=pcbnew.F_SilkS
for f in b.GetFootprints(): f.Reference().SetVisible(False)
# back
st('PC USB',88.0,83.0,.8); st('SERIAL USB',10.6,82.6,.8); st('BACKUP A',49.9,80.0,.7); st('BACKUP B',49.9,90.6,.7); st('64 MB',63.0,76.5,.7); st('BOOT',87.0,92.2,.7)
st('SECURE',79.6,70.2,.7); st('ELEMENT',79.6,69.0,.7); st('CASE',57.0,99.25,.7); st('GND',60.6,99.25,.7); st('CR2032, + OUTWARD',12.8,96.6,.8)
for i,t in enumerate(('3V3','DIO','CLK','RST','NC','GND')): st(t,DX+40.6+2.54*i,99.1,.7)
st('SCREEN PINS 1, 2: GND FIRST',36.8,66.9,.7); st('I2C TO SLOT',82.2,52.0,.7)
ox,oy=36.975,33.795
for a,c in(((ox,oy),(ox+40,oy)),((ox+40,oy),(ox+40,oy+25)),((ox+40,oy+25),(ox,oy+25)),((ox,oy+25),(ox,oy))):
    q=pcbnew.PCB_SHAPE(b); q.SetShape(pcbnew.SHAPE_T_SEGMENT); q.SetStart(XY(*a)); q.SetEnd(XY(*c)); q.SetWidth(mm(.12)); q.SetLayer(pcbnew.B_SilkS); b.Add(q)
st('DAUGHTER BOARD, CHIPS OUTWARD',59.5,37.0,1.0); st('MATCH THE SCREW HOLE',51.0,35.2,.7); st('1',74.9,56.3,.8); st('2',74.9,53.75,.8)
st('DIY HSM v5b LARGE',50.0,17.6,1.6); st('UNTESTED DESIGN',50.0,15.2,.9)
# front: key names under the switches, to help fitting the caps
for r,p in P.items():
    if r[:2]=='SW' and r!='SW1': st(p[1],p[5]-2.54,p[6]+5.08+4.4,1.0,0,FS)
st('GREEN',P['D1'][5]-1.27,81.0,.8,0,FS); st('RED',P['D2'][5]-1.27,81.0,.8,0,FS); st('SCREEN',43.0,79.6,1.0,0,FS); st('1',37.2,76.6,.8,0,FS)
st('PC',88.6,90.0,1.4,0,FS); st('SERIAL',13.0,77.2,1.0,0,FS); st('DIY HSM v5b LARGE',78.0,86.2,1.3,0,FS)
