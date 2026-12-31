for f in b.GetFootprints(): f.Reference().SetVisible(False)
st('KEYPAD PANEL',22.0,26.0,1.1); st('CONSOLE RS-232',5.5,25.3,.7); st('PC USB',80.6,36.9,.9)
st('BACKUP A',14.0,60.5,.6,90); st('BACKUP B',27.0,60.5,.6,90); st('BOOT',DX+50.4,DY+29.72,.7); st('64 MB',49.5,16.3,.8)
st('SECURE',DX+44.3,DY+7.4,.75); st('ELEMENT',DX+44.3,DY+6.2,.75); st('CASE',29.0,36.9,.7); st('GND',32.4,36.9,.7); st('CR2032, + UP',31.5,21.3,.9)
for i,t in enumerate(('3V3','DIO','CLK','RST','NC','GND')): st(t,DX+40.6+2.54*i,DY+34.05,.7)
st('DIY HSM v5a LARGE',58.5,2.2,1.2); st('UNTESTED DESIGN',12.6,1.6,.8)

from design5a import SX,SY
for k,(ox,oy) in SLOT.items():
    for a,c in(((ox,oy),(ox+40,oy)),((ox+40,oy),(ox+40,oy+25)),((ox+40,oy+25),(ox,oy+25)),((ox,oy+25),(ox,oy))):
        q=pcbnew.PCB_SHAPE(b); q.SetShape(pcbnew.SHAPE_T_SEGMENT); q.SetStart(XY(*a)); q.SetEnd(XY(*c)); q.SetWidth(mm(.12)); q.SetLayer(pcbnew.F_SilkS); b.Add(q)
    st(f'SLOT {k}',ox+32.8,oy+6.4,1.3); st('MATCH THE SCREW HOLE',ox+27,oy+2.4,.7)
    st('1',ox+SX-2.2,oy+SY,.8); st('7',ox+SX-2.2,oy+SY+2.54,.8)
st('SLOT I2C',38.0,37.1,.7)
