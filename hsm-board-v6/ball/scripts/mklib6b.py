"""Make lib/HSM6B.kicad_sym: the 16-line memory chip, from AP Memory's data sheet rev 1.0 (ball map, page 4), and the 1.8 V regulator, whose pins match KiCad's TLV70218_SOT23-5."""
import sys
L=sys.argv[1]
ef='(effects (font (size 1.27 1.27)))'
def sym(n,left,right):
    h=2.54*(max(len(left),len(right))+1)/2; h=round(h/1.27)*1.27; o=f'\t(symbol "{n}"\n\t\t(exclude_from_sim no)\n\t\t(in_bom yes)\n\t\t(on_board yes)\n'
    for k,v in(('Reference','U'),('Value',n),('Footprint',''),('Datasheet',''),('Description','')): o+=f'\t\t(property "{k}" "{v}" (at 0 0 0) {ef})\n'
    o+=f'\t\t(symbol "{n}_0_1" (rectangle (start -12.7 {h}) (end 12.7 {-h}) (stroke (width 0.254) (type default)) (fill (type background))))\n\t\t(symbol "{n}_1_1"\n'
    for side,l in((0,left),(1,right)):
        for i,(num,nm,t) in enumerate(l): o+=f'\t\t\t(pin {t} line (at {15.24 if side else -15.24} {h-2.54*(i+1):.2f} {180 if side else 0}) (length 2.54) (name "{nm}" {ef}) (number "{num}" {ef}))\n'
    return o+'\t\t)\n\t)\n'
B='bidirectional'; dq='D3 D2 C4 D4 D5 E3 E2 E1 C2 B1 A2 A4 A5 B4 B5 C5'.split()
t=sym('APS256XXN-OB9-BG',[(a,f'DQ{i}',B) for i,a in enumerate(dq)],[('C3','DQS/DM0',B),('B3','DQS/DM1',B),('B2','CLK','input'),('A3','~{CE}','input'),('D1','VDD','power_in'),('E4','VDD','power_in'),('C1','VSS','power_in'),('E5','VSS','power_in')])
t+=sym('TLV70218DBV',[('1','IN','power_in'),('3','EN','input'),('2','GND','power_in')],[('5','OUT','power_out'),('4','NC','no_connect')])
open(f'{L}/HSM6B.kicad_sym','w').write('(kicad_symbol_lib\n\t(version 20241209)\n\t(generator "hand")\n'+t+')\n')
