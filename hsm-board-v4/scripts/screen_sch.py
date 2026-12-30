"""Add the optional screen, its backlight switch and the second button to the version 4 schematic.
Run after gen4_sch.py: python3 tools/screen_sch.py v4base/RP2354.kicad_sch v4/RP2354.kicad_sch screenpaths.json"""
import re,uuid,sys,json
sys.path.insert(0,'tools'); from k import parse,kids
src=open('tools/gen3_sch.py').read(); g1=open('tools/gen_sch.py').read()
exec(src[src.index('def mk('):src.index("NEW=mk(")])
s=open(sys.argv[1]).read(); P=sys.argv[2]
new=mk('SCREEN_FPC8',{1:'LED_A',2:'GND',3:'RESET',4:'D/C',5:'DATA',6:'CLK',7:'VDD',8:'CS',9:'SHELL'})+mk('PMOS_SOT23',{1:'G',2:'S',3:'D'})
i=s.index('(lib_symbols\n')+len('(lib_symbols\n'); s=s[:i]+new+s[i:]
h=g1[g1.index("T=parse(s); libs"):g1.index("SO='Package_SO")].replace("mpn='',hide=False,bom='yes'):","mpn='',hide=False,bom='yes',dnp='no'):").replace("(dnp no)","(dnp {dnp})").replace('pw=[200]','pw=[600]')
U=lambda:str(uuid.uuid4()); ROOT='75796f0e-c7bb-4022-b2fb-227ab57b0aaa'
exec(h); exec(src[src.index('def nc(p)'):src.index("text('Certified")])
def labelL(n,p): label(n,p); out[-1]=out[-1].replace(f'{p[0]} {p[1]} 0)',f'{p[0]} {p[1]} 180)').replace('(justify left bottom)','(justify right bottom)')
def chip(l,ref,val,fp,x,y,mpn,m):
    for n_,q in sym(l,ref,val,fp,x,y,mpn).items(): (labelL if q[0]<x else label)(m[int(n_)],q)
R0='Resistor_SMD:R_0402_1005Metric'; C0='Capacitor_SMD:C_0402_1005Metric'; V='+3V3'
text('OPTIONAL: screen ER-TFT1.14-2 on J5, and second button. A CA-only board works without this group.',60.96,322.58)
text('Backlight is on when GPIO2 is low. It stays off until firmware drives it.',60.96,327.66)
chip('HSM:SCREEN_FPC8','J5','503480-0800','hsm:Molex_503480-0800',88.9,350.52,'5034800800',{1:'SCR_LED',2:'GND',3:'o3',4:'o8',5:'o11',6:'o10',7:V,8:'o9',9:'GND'})
chip('HSM:PMOS_SOT23','Q1','AO3401A','Package_TO_SOT_SMD:SOT-23',137.16,350.52,'AO3401A',{1:'o2',2:V,3:'SCR_BL'})
two('Device:R','R80','10k',R0,60.96+15.24,383.54,'0402WGF1002TCE',V,'o2')
two('Device:R','R81','22',R0,60.96+30.48,383.54,'0402WGF220JTCE','SCR_BL','SCR_LED')
two('Device:C','C80','1uF',C0,60.96+45.72,383.54,'CL05A105KA5NQNC',V,'GND')
two('Switch:SW_Push','SW4','NEXT','USB-C-Power-tester:SW_Push_1P1T_NO_CK_KMR2',137.16,383.54,'KMR241G LFS','o19','GND')
i=s.index('\n\t(symbol\n')+1; s=s[:i]+''.join(out)+s[i:]
open(P,'w').write(s); json.dump(paths,open(sys.argv[3],'w'))
