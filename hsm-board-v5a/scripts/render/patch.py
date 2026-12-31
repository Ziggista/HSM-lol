import re,sys
S='/home/claude/hsm-lol/hsm-board-v5a/'
def model(p,off=(0,0,0),rot=(0,0,0)): return '\t\t(model "%s"\n\t\t\t(offset\n\t\t\t\t(xyz %g %g %g)\n\t\t\t)\n\t\t\t(scale\n\t\t\t\t(xyz 1 1 1)\n\t\t\t)\n\t\t\t(rotate\n\t\t\t\t(xyz %g %g %g)\n\t\t\t)\n\t\t)\n'%(p,*off,*rot)
W=lambda n:'/r/w/m/%s.wrl'%n
def patch(src,dst,ch):
    s=open(S+src).read(); parts=re.split(r'(?=\n\t\(footprint )',s); seen=set()
    for i,b in enumerate(parts):
        r=re.search(r'"Reference" "([^"]*)"',b)
        if not b.startswith('\n\t(footprint') or not r or r[1] not in ch: continue
        keep,new=ch[r[1]]; seen.add(r[1])
        if not keep: b=re.sub(r'\t\t\(model .*?\n\t\t\)\n','',b,flags=re.S)
        e=b.index('\n\t)')+1; parts[i]=b[:e]+''.join(new)+b[e:]
    assert seen==set(ch),set(ch)-seen
    open(dst,'w').write(''.join(parts))
PS='${KICAD9_3DMODEL_DIR}/Connector_PinSocket_2.54mm.3dshapes/PinSocket_2x06_P2.54mm_Vertical.step'
PH='${KICAD9_3DMODEL_DIR}/Connector_PinHeader_2.54mm.3dshapes/PinHeader_2x06_P2.54mm_Vertical.step'
R=lambda n:(0,[model(W(n))])
patch('daughter-boards/nxp-w72/kicad/W72.kicad_pcb','w/W72.kicad_pcb',{'U1':R('W72U1'),'Y1':(0,[]),'J2':(0,[]),'J1':(0,[model(PH,(2.54,0,-1.6),(0,180,0))])})
main={'U6':R('U6'),'U7':R('U7'),'L1':R('L1'),'J1':R('USBC'),'J3':R('RJ45'),'SW1':R('KMR2'),'J2':(0,[]),'J5':(0,[model(PS,(2.54,0,0))]),'J6':(0,[model(PS,(2.54,0,0))])}
main['U1']=(1,[model(W('U1TXT'))])
main['BT1']=(1,[model(W('CELL'),(0,0,float(sys.argv[1])))])
patch('kicad/HSM5a.kicad_pcb','w/MAIN0.kicad_pcb',main)
main['H5']=(1,[model(W('SPACER11')),model('/r/w/W72.wrl',(0,0,11.8))])
patch('kicad/HSM5a.kicad_pcb','w/MAIN.kicad_pcb',main)
k={f'SW{i}':(0,[model(W(f'KEY{i}'))]) for i in range(1,22)}
k['D1']=(0,[model('${KICAD9_3DMODEL_DIR}/LED_THT.3dshapes/LEDG.step')])
k['J2']=(1,[model(W('OLED'),rot=(0,0,90))])
patch('daughter-boards/keypad/kicad/KEYPAD.kicad_pcb','w/KEYPAD.kicad_pcb',k)
