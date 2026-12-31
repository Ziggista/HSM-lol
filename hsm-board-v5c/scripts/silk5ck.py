BS=pcbnew.B_SilkS
for f in b.GetFootprints(): f.Reference().SetVisible(False)
for r,(sy,val,*q) in P.items():
    if r[:2]=='SW': x,y=q[3]-2.54,q[4]-5.08; st(val,x,y-8.4,1.1); st(val,x,y+8.2,1.1,0,BS)
KN=('LT','1A','1B','2A','2B','3A','R1','R2','R3','R4','OK','GND')
for i,t in enumerate(KN): st(t,P['J1'][5]+2.54*i,P['J1'][6]+2.4,.8); st(t,P['J1'][5]+2.54*i,P['J1'][6]-2.4,.8,0,BS)
st('LIVE',54.6,83.6,1.1); st('LED, FLAT SIDE DOWN',54.6,82.0,.8,0,BS)
st('DIY HSM v5c LARGE, KEYS',30.5,85.5,1.5); st('PINS GO ON THE OTHER SIDE',30.5,82.6,1.0); st('MAIN BOARD J7, PIN FOR PIN',30.5,86.0,1.2,0,BS); st('UNTESTED DESIGN',30.5,83.0,1.0,0,BS)
