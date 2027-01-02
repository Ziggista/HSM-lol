BS=pcbnew.B_SilkS
for f in b.GetFootprints(): f.Reference().SetVisible(False)
for r,(sy,val,fp,mpn,lcsc,x,y,rot,n,bom) in P.items():
    if r[:2]=='SW': st(val,x,y-(9.15 if rot and len(val)>1 else 7.5),1.2 if len(val)<2 else 1.0); st(val,x,y,1.5,0,BS)
KN=('LT','1A','1B','2A','2B','3A','R1','R2','R3','R4','OK','G')
for i,t in enumerate(KN): st(t,P['J1'][5]+2.54*i,P['J1'][6]+2.4,1.0)
st('LIVE',74.5,H-12.8,1.0); st('CONTACTS DOWN',45.7,H-13.4,1.0)
st('DIY HSM v6, SOFT KEYS A',20.5,H-9.5,1.3); st('PINS GO ON THE BACK',20.5,H-12.2,1.0)
st('UNTESTED DESIGN',45,H-17,1.0,0,BS)
