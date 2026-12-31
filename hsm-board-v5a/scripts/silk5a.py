for f in b.GetFootprints(): f.Reference().SetVisible(False)
KEYS=[('SW%d'%(11+i),k) for i,k in enumerate('123456789*0#')]
for r,k in KEYS: x,y=P[r][5:7]; st(k,x,y+4.4,2.2)
st('APPROVE',35.0,12.2,1.5); st('OK',6.8,9.5,1.0); st('ERR',6.6,6.5,1.0)
st('SCREEN',57.8,69.0,1.0)
for i,t in enumerate(('GND','VCC','SCL','SDA')): st(t,54.0+2.54*i,64.4,.7)
st('BRIDGE LEFT: GND FIRST',47.6,68.7,.7); st('RIGHT: VCC FIRST',46.5,61.0,.7)
st('CONSOLE RS-232',84.5,64.6,1.0); st('PC USB',95.6,36.9,.9)
st('BACKUP A',DX+13.1,DY+22.4,.6,90); st('BACKUP B',DX+13.1,DY+30.4,.6,90); st('BOOT',DX+50.4,DY+29.72,.7); st('64 MB',57.5,16.3,.8)
st('SECURE',DX+44.3,DY+7.4,.75); st('ELEMENT',DX+44.3,DY+6.2,.75); st('CASE',56.0,59.6,.7); st('GND',63.2,59.6,.7); st('CR2032, + UP',52.0,56.2,.9)
for i,t in enumerate(('3V3','DIO','CLK','RST','NC','GND')): st(t,DX+40.6+2.54*i,DY+34.05,.7)
st('DIY HSM v5a LARGE',22.0,66.6,1.6); st('UNTESTED DESIGN',72.0,3.0,1.0)

from design5a import SX,SY
for k,(ox,oy) in SLOT.items():
    for a,c in(((ox,oy),(ox+40,oy)),((ox+40,oy),(ox+40,oy+25)),((ox+40,oy+25),(ox,oy+25)),((ox,oy+25),(ox,oy))):
        q=pcbnew.PCB_SHAPE(b); q.SetShape(pcbnew.SHAPE_T_SEGMENT); q.SetStart(XY(*a)); q.SetEnd(XY(*c)); q.SetWidth(mm(.12)); q.SetLayer(pcbnew.F_SilkS); b.Add(q)
    st(f'SLOT {k}',ox+8,oy+20,1.8); st('MATCH THE SCREW HOLE',ox+12,oy+17,.8)
    st('1',ox+SX-2.2,oy+SY,.8); st('7',ox+SX-2.2,oy+SY+2.54,.8)
st('SLOT I2C',67.3,68.6,.7)
