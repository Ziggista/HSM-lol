HIDE={'C1','C2','C3','C4','C5','C6','C7','C8','C9','C10','C11','C12','C13','C15','C45','C46','R63','R64','R65','L1','Y1','R10','TP1','TP2','H1','H2','H3','H4','J1','J2','J5','SW1','SW3','SW4','D1','D2','C42','C14','F1','R52','R53','U5','R61','R62','C80','R80','R81','Q1','U2','R55','R56','R57','R58','R59','R60','C43','C44','U6','U3','U4','U1'}
for f in b.GetFootprints():
    if f.GetReference() in HIDE: f.Reference().SetVisible(False)
st('APPROVE',3.6,30.7,.75); st('NEXT',3.2,16.3,.75); st('OK',20.6,21.0,.75); st('ERR',20.4,19.3,.75)
st('COPY A',13.1,22.4,.75,90); st('COPY B',13.1,30.4,.75,90); st('BOOT',50.4,29.72,.7)
st('SECURE',44.3,7.4,.75); st('ELEMENT',44.3,6.2,.75); st('SCREEN (OPTIONAL)',25.5,9.6,.8); st('CASE',22.6,37.0,.7); st('GND',25.14,37.0,.7)
for i,t in enumerate(('3V3','DIO','CLK','RST','SWO','GND')): st(t,40.6+2.54*i,34.05,.7)
st('DIY HSM v5',28.5,4.2,1.2); st('STM32U5A5',37.05,25.05,.8); st('UNTESTED DESIGN',28.5,2.4,.8)
