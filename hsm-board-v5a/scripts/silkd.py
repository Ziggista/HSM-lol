for f in b.GetFootprints(): f.Reference().SetVisible(False)
if NAME!='KEYPAD': st('1',1.8,2.5,.8); st('7',1.8,5.04,.8)
if NAME=='TPM32':
    st('32-PAD TPM',9.0,22.9,1.3); st('INFINEON / SEALSQ',11.6,20.9,.8); st('PAD 6 TO GND',9.0,10.9,.7)
    for r,(sy,val,*q) in P.items():
        if r[:2]=='TP': x,y=q[3],q[4]; st(val[4:],x-1.6 if x>30 else x+1.6 if x<10 else x,y-1.6 if 10<x<30 else y,.7)
if NAME=='W72':
    st('NXP W72',27.6,22.9,1.3); st('BOOT LOADER',5.4,13.7,.7); st('TAMP',34.9,8.0,.7)
    for i,n in enumerate(('3V3','DIO','CLK','RST','GND')): st(n,2.0+i*2.54,20.6,.7)
if NAME=='BLANK':
    st('BLANK ADAPTER',25.8,1.6,1.0)
    for i,n in enumerate(('CS','DI','DO','CK','INT','RST','SCL','SDA','3V3','GND')): st(n,3.2+i*2.54,10.3 if i<8 else 6.9,.7)
    for i in range(4): st(str(i+1),2.8,20.8-i*2.54,.7); st(str(8-i),21.0,20.8-i*2.54,.7)
if NAME!='KEYPAD': st('UNTESTED',33.0 if NAME!='BLANK' else 35.6,1.5 if NAME!='BLANK' else 4.0,.8)
if NAME=='KEYPAD':
    for r,(sy,val,*q) in P.items():
        if r[:2]=='SW': st(val,q[3],q[4]+8.6 if r!='SW21' else q[4]+11,1.5); st(val,q[3],q[4]-6.0,1.2,0,pcbnew.B_SilkS)
    for i,t in enumerate(('GND','VCC','SCL','SDA')): st(t,21.89+2.54*i,113.0,.7)
    st('BRIDGE LEFT: GND FIRST',39.0,113.0,.7); st('RIGHT: VCC FIRST',36.0,105.6,.7)
    for a,c in(((8,79.2),(43.4,79.2)),((43.4,79.2),(43.4,113.7)),((8,113.7),(8,79.2))):
        q=pcbnew.PCB_SHAPE(b); q.SetShape(pcbnew.SHAPE_T_SEGMENT); q.SetStart(XY(*a)); q.SetEnd(XY(*c)); q.SetWidth(mm(.12)); q.SetLayer(pcbnew.F_SilkS); b.Add(q)
    st('SCREEN',25.7,98.0,2.0); st('OK',53.3,84.8,1.2); st('ERR',63.3,84.8,1.2); st('DIY HSM v5a KEYPAD',63.0,81.2,1.2); st('UNTESTED DESIGN',64.0,96.8,1.0)
    st('CABLE TO J7, STRIPE AT PIN 1',64.0,96.8,1.0,0,pcbnew.B_SilkS); st('SOCKETS GO THIS SIDE',50.0,2.0,1.0,0,pcbnew.B_SilkS)
