"""Make lib/HSM6.kicad_sym: the memory chip's symbol, drawn from AP Memory's data sheet rev 4.0 (ball map, page 3), and TI's TLV62569DBV, whose pins match KiCad's TLV62568DBV."""
import re,sys
L=sys.argv[1]
ef='(effects (font (size 1.27 1.27)))'
def sym(n,left,right):
    h=2.54*(max(len(left),len(right))+1)/2; h=round(h/1.27)*1.27; o=f'\t(symbol "{n}"\n\t\t(exclude_from_sim no)\n\t\t(in_bom yes)\n\t\t(on_board yes)\n'
    for k,v in(('Reference','U'),('Value',n),('Footprint',''),('Datasheet',''),('Description','')): o+=f'\t\t(property "{k}" "{v}" (at 0 0 0) {ef})\n'
    o+=f'\t\t(symbol "{n}_0_1" (rectangle (start -12.7 {h}) (end 12.7 {-h}) (stroke (width 0.254) (type default)) (fill (type background))))\n\t\t(symbol "{n}_1_1"\n'
    for side,l in((0,left),(1,right)):
        for i,(num,nm,t) in enumerate(l): o+=f'\t\t\t(pin {t} line (at {15.24 if side else -15.24} {h-2.54*(i+1):.2f} {180 if side else 0}) (length 2.54) (name "{nm}" {ef}) (number "{num}" {ef}))\n'
    return o+'\t\t)\n\t)\n'
B='bidirectional'; dq=[('D3','DQ0'),('D2','DQ1'),('C4','DQ2'),('D4','DQ3'),('D5','DQ4'),('E3','DQ5'),('E2','DQ6'),('E1','DQ7')]
t=sym('APS6408L-3OBM-BA',[(a,b,B) for a,b in dq]+[('C3','DQS/DM',B),('B2','CLK','input'),('A3','~{CE}','input'),('A4','~{RST}','input')],
 [('B4','VDD','power_in'),('D1','VDDQ','power_in'),('E4','VDDQ','power_in'),('B3','VSS','power_in'),('C1','VSSQ','power_in'),('E5','VSSQ','power_in')]+[(x,'RFU' if x=='C2' else 'NC','no_connect') for x in('A2','A5','B1','B5','C2','C5')])
s=open(f'{L}/Regulator_Switching.kicad_sym').read(); a=s.index('\t(symbol "TLV62568DBV"\n'); e=s.index('\n\t)\n',a)+4
t+=s[a:e].replace('TLV62568DBV','TLV62569DBV')
open(f'{L}/HSM6.kicad_sym','w').write('(kicad_symbol_lib\n\t(version 20241209)\n\t(generator "hand")\n'+t+')\n')
# the CH340C's symbol, as version 5c's circuit has it
s=open(sys.argv[2]).read(); a=s.index('\t\t(symbol "HSM5A:CH340C"\n'); e=s.index('\n\t\t)\n',a)+5
b=''.join(l[1:]+'\n' for l in s[a:e].rstrip('\n').split('\n')).replace('"HSM5A:CH340C"','"CH340C"')
f=f'{L}/HSM6.kicad_sym'; t=open(f).read(); open(f,'w').write(t[:t.rindex(')')]+b+')\n')
