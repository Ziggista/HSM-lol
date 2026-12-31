for f in b.GetFootprints(): f.Reference().SetVisible(False)
st('1',1.8,2.5,.8); st('7',1.8,5.04,.8)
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
st('UNTESTED',33.0 if NAME!='BLANK' else 35.6,1.5 if NAME!='BLANK' else 4.0,.8)
