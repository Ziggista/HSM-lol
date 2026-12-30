"""Turn the version 3 schematic into version 4: drop the TPM group, add the MCX W72 group.
Run from the work folder: python3 tools/gen4_sch.py v3/kicad/RP2354.kicad_sch v4/RP2354.kicad_sch v4paths.json"""
import re,uuid,sys,json
sys.path.insert(0,'tools'); from k import parse,kids
src=open('tools/gen3_sch.py').read(); g1=open('tools/gen_sch.py').read()
f=src[src.index('def mk('):src.index("NEW=mk(")]; exec(f)
s=open(sys.argv[1]).read(); P=sys.argv[2]
# --- remove the TPM group: every top-level item inside its box on the page
X0,X1,Y0,Y1=215,405,250,330
items=re.compile(r'\t\((symbol|label|no_connect|text|wire)[ \n][\s\S]*?\n\t\)\n'); n=[0]
head,body=s[:s.index('\n\t)\n',s.index('(lib_symbols'))+4],s[s.index('\n\t)\n',s.index('(lib_symbols'))+4:]
def drop(m):
    a=re.search(r'\((?:at|xy) ([-\d.]+) ([-\d.]+)',m[0]); x,y=float(a[1]),float(a[2])
    if X0<=x<=X1 and Y0<=y<=Y1 and (x<305 or y>270): n[0]+=1; return ''
    return m[0]
body=items.sub(drop,body); print('removed',n[0])
W={1:'PTB3/SOUT',2:'PTB4',3:'PTB5',4:'VDD_IO_ABC',5:'SWITCH_WAKEUP_B',6:'VDD_SWITCH',7:'VOUT_SWITCH',8:'PTA0/SWDIO',9:'PTA1/SWCLK',10:'PTA4/BOOT_CONFIG',11:'PTA16',12:'PTA17',13:'PTA18',14:'PTA19',15:'VDD_LDO_CORE',16:'VDD_CORE',17:'PTA20',18:'PTA21',19:'VSS_DCDC',20:'DCDC_LX',21:'VDD_IO_D/DCDC',22:'VDD_SYS',23:'PTD0/RESET_b',24:'PTD1/NMI_b',25:'PTD2/TAMPER0',26:'PTD3',27:'PTD4',28:'PTD5',29:'VDD_ANA',30:'VREF_OUT',31:'XTAL_OUT',32:'XTAL',33:'EXTAL',34:'VDD_RF',35:'ANT_2P4GHZ',36:'VPA_2P4GHZ',37:'PTC0',38:'PTC1',39:'PTC2',40:'PTC3',41:'VDD_CORE',42:'PTC4',43:'PTC5/READY',44:'PTC6',45:'PTC7',46:'PTB0/PCS0',47:'PTB1/SIN',48:'PTB2/SCK',49:'VSS'}
new=mk('MCXW727',W).replace('-12.7 ','-20.32 ').replace('end 12.7','end 20.32').replace('at -15.24','at -22.86').replace('at 15.24','at 22.86')
new+=mk('TESTPAD',{1:'TP'})
# drop the TPM symbol, add ours
i=head.index('\t\t(symbol "HSM:TPM_QFN32"'); j=head.index('\n\t\t)\n',i)+5; head=head[:i]+new+head[j:]
s=head+body
h=g1[g1.index("T=parse(s); libs"):g1.index("SO='Package_SO")].replace("mpn='',hide=False,bom='yes'):","mpn='',hide=False,bom='yes',dnp='no'):").replace("(dnp no)","(dnp {dnp})").replace("(project \"RP2354\"","(project \"RP2354\"")
U=lambda:str(uuid.uuid4()); ROOT='75796f0e-c7bb-4022-b2fb-227ab57b0aaa'
exec(h); exec(src[src.index('def nc(p)'):src.index("text('Certified")])
R0='Resistor_SMD:R_0402_1005Metric'; C0='Capacitor_SMD:C_0402_1005Metric'; V='+3V3'
def labelL(n,p): label(n,p); out[-1]=out[-1].replace(f'{p[0]} {p[1]} 0)',f'{p[0]} {p[1]} 180)').replace('(justify left bottom)','(justify right bottom)')
def place(l,ref,val,fp,x,y,mpn,m):
    for n_,q in sym(l,ref,val,fp,x,y,mpn).items():
        t=m.get(int(n_))
        if t is None: nc(q)
        else: (labelL if q[0]<x else label)(t,q)
text('ML-DSA signing chip: SPI1 on GPIO24 to 27, boot select GPIO23, ready GPIO28, reset GPIO29 (drive open-drain).',210.82,261.62)
text('Radio and DC-DC converter not used',210.82,266.7)
nets={1:'o24',46:'o25',48:'o26',47:'o27',10:'o23',43:'o28',23:'o29',8:'W72_SWDIO',9:'W72_SWCLK',25:'W72_TAMPER',24:'W72_NMI',4:V,6:V,15:V,21:V,29:V,34:V,16:'W72_CORE',41:'W72_CORE',22:'W72_SYS',32:'W72_XTAL',33:'W72_EXTAL',19:'GND',49:'GND'}
place('HSM:MCXW727','U8','MCXW727AMFTBT','hsm:NXP_SOT619-17_HVQFN48',259.08,302.26,'MCXW727AMFTBT',nets)
C1='CL05B104KA5NNNC'; C10='CL05A105KA5NQNC'; C47='GRM155D80E475ME47J'; K10='0402WGF1002TCE'; K4='0402WGF4701TCE'; y=276.86; X=lambda k:304.8+k*12.7
for k,(r,v,m,a) in enumerate((('C50','100nF',C1,V),('C51','100nF',C1,V),('C52','4.7uF',C47,V),('C56','1uF',C10,V),('C58','100nF',C1,V),('C59','100nF',C1,V))): two('Device:C',r,v,C0,X(k),y,m,a,'GND')
for k,(r,v,m,a) in enumerate((('C53','4.7uF',C47,'W72_CORE'),('C54','1uF',C10,'W72_CORE'),('C55','100nF',C1,'W72_CORE'),('C57','4.7uF',C47,'W72_SYS'))): two('Device:C',r,v,C0,X(k),y+20.32,m,a,'GND')
for k,(r,v,m,a,b) in enumerate((('R71','10k',K10,V,'o29'),('R72','10k',K10,V,'W72_NMI'),('R73','4.7k',K4,'o23','GND'),('R74','4.7k',K4,'o28','GND'))): two('Device:R',r,v,R0,X(k),y+40.64,m,a,b)
text('UNFITTED: 32 MHz crystal, only if NXP firmware turns out to need it',345.44,309.88)
for k,(r,v,n_) in enumerate((('TP1','W72 SWDIO','W72_SWDIO'),('TP2','W72 SWCLK','W72_SWCLK'),('TP3','CASE SWITCH','W72_TAMPER'))):
    q=sym('HSM:TESTPAD',r,v,'TestPoint:TestPoint_THTPad_D1.5mm_Drill0.7mm',332.74,340.36+k*25.4,bom='no'); labelL(n_,q['1'])
q=sym('wazombi:Crystal_GND24_Small','Y2','32MHz (not fitted)','Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm',381.0,325.12,dnp='yes',bom='no')
for p_,n_ in((1,'W72_XTAL'),(3,'W72_EXTAL'),(2,'GND'),(4,'GND')): label(n_,q[str(p_)])
i=s.index('\n\t(symbol\n')+1; s=s[:i]+''.join(out)+s[i:]
open(P,'w').write(s); json.dump(paths,open(sys.argv[3],'w'))
