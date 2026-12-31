"""Put this library's 3D models on a board that uses KiCad's own footprints (or this project's), without changing any pad or track.
Run with the Python that comes with KiCad 9:
    python3 attach_models.py in.kicad_pcb out.kicad_pcb [--screen J2] [--keycaps]
--screen REF   the 1x4 socket that the OLED module plugs into (pin 1 to pin 1)
--keycaps      put a blank 1u keycap on every key switch
Then set HSM_PARTS_3D to the hsm-parts.3dshapes folder: in KiCad under Preferences > Configure Paths, or `kicad-cli pcb render -D HSM_PARTS_3D=/path ...`"""
import sys, pcbnew
M='${HSM_PARTS_3D}/'
# footprint name: (keep the footprint's own model?, [(model, offset, rotation)])
MAP={
 'USB_C_Receptacle_HRO_TYPE-C-31-M-12':(0,[('USB_C_HRO_TYPE-C-31-M-12',(0,0,0),(0,0,0))]),
 'SW_Push_1P1T_XKB_TS-1187A':(0,[('SW_XKB_TS-1187A-B-A-B',(0,0,0),(0,0,0))]),
 'L_Murata_DFE201610P':(0,[('L_Murata_DFE201612P',(0,0,0),(0,0,0))]),
 'NXP_SOT619-17_HVQFN48':(0,[('NXP_SOT619-17_HVQFN48',(0,0,0),(0,0,0))]),
 'NXP_SOT917-7_HVQFN20':(0,[('NXP_SOT917-7_HVQFN20',(0,0,0),(0,0,0))]),
 'WSON-8-1EP_8x6mm_P1.27mm_EP3.4x4.3mm':(0,[('Winbond_WSON-8_8x6mm_P1.27mm',(0,0,0),(0,0,0))]),
 'BatteryHolder_Keystone_3034_1x20mm':(1,[('CR2032_Cell',(0,0,0),(0,0,0))]),
 'SW_Cherry_MX_1.00u_PCB':(0,[('SW_MX_5pin_Milky_Yellow',(-2.54,-5.08,0),(0,0,0))]),
 'SW_Hotswap_Kailh_MX_1.00u':(0,[('SW_MX_5pin_Milky_Yellow',(0,0,0),(0,0,0)),('Kailh_CPG151101S11',(0,0,'-board'),(0,0,0))]),
}
CAP={'SW_Cherry_MX_1.00u_PCB':(-2.54,-5.08,0),'SW_Hotswap_Kailh_MX_1.00u':(0,0,0)}
def add(f,name,off,rot):
    m=pcbnew.FP_3DMODEL(); m.m_Filename=M+name+'.step'; m.m_Offset=pcbnew.VECTOR3D(*map(float,off)); m.m_Rotation=pcbnew.VECTOR3D(*map(float,rot)); f.Models().push_back(m)
LED={'KT-0603G':'LED_KT-0603G','KT-0603R':'LED_KT-0603R','GREEN':'LED_KT-0603G','RED':'LED_KT-0603R'}   # a light's value, or its maker's number
def attach(b,screen=None,keycaps=False):
    t=pcbnew.ToMM(b.GetDesignSettings().GetBoardThickness()); n=0; found=False
    for f in b.GetFootprints():
        k=str(f.GetFPID().GetLibItemName())
        if k in MAP:
            keep,L=MAP[k]; n+=1
            old=[m for m in f.Models() if 'HSM_PARTS_3D' not in m.m_Filename] if keep else []
            f.Models().clear()
            for m in old: f.Models().push_back(m)
            for name,off,rot in L: add(f,name,tuple(-t if v=='-board' else v for v in off),rot)
            if keycaps and k in CAP: add(f,'Keycap_1u',CAP[k],(0,0,0))
        if k=='LED_0603_1608Metric' and f.GetValue() in LED: f.Models().clear(); add(f,LED[f.GetValue()],(0,0,0),(0,0,0)); n+=1
        if screen and f.GetReference()==screen:   # 1x4 socket, 8.5 mm tall, and the 2.5 mm plastic of the module's own pins
            assert f.GetPadCount()==4,'the screen socket should have 4 pads'
            keep=[m for m in f.Models() if 'HSM_PARTS_3D' not in m.m_Filename]; f.Models().clear()
            for m in keep: f.Models().push_back(m)
            add(f,'OLED_1.3in_SH1106_I2C_35.4x33.5mm',(0,0,11),(0,0,90)); n+=1; found=True
    assert found or not screen,f'no footprint {screen}'
    return n
if __name__=='__main__':
    a=sys.argv[1:]; s=None
    if '--screen' in a: i=a.index('--screen'); s=a[i+1]; del a[i:i+2]
    c='--keycaps' in a; a=[x for x in a if x!='--keycaps']
    b=pcbnew.LoadBoard(a[0]); print(attach(b,s,c),'footprints given models'); pcbnew.SaveBoard(a[1],b)
