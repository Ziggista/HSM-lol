import re,uuid,sys
sys.path.insert(0,'/tmp/work'); from k import parse,kids
src=open('/tmp/kc/gen_sch.py').read(); a=src.index("P='/tmp/kc/hsm"); e=src.index("chip('U3',50.8")
h=src[a:e].replace('/tmp/kc/hsm/','/tmp/kc/v3/').replace('/tmp/kc/v1/','/tmp/kc/hsm/')
i=h.index("L=lib("); j=h.index("i=s.index('(lib_symbols"); h=h[:i]+"L=NEW\n"+h[j:]
h=h.replace("""s=s.replace('(paper "A4")'""","""s=s.replace('(paper "A3")'""").replace("pw=[200]","pw=[300]")
h=h.replace("mpn='',hide=False,bom='yes'):","mpn='',hide=False,bom='yes',dnp='no'):").replace("(dnp no)","(dnp {dnp})")
SE={1:'LB',2:'NC',3:'IO1',4:'NC',5:'NC',6:'NC',7:'NC',8:'NC',9:'NC',10:'SCL',11:'SDA',12:'VIN',13:'CLK',14:'RST_N',15:'VOUT',16:'IO2',17:'LA',18:'VDD',19:'VSS',20:'NC',21:'EP'}
QS={1:'VCC',2:'GND',3:'GPIO',4:'GPIO',5:'NC',6:'I2C_SEL',7:'GPIO_PP',8:'VCC',9:'GND',10:'NC',11:'NC',12:'NC',13:'NC',14:'VCC',15:'NC',16:'GND',17:'RST',18:'PIRQ',19:'SPI_CLK',20:'SPI_CS',21:'SPI_MOSI',22:'VCC',23:'GND',24:'SPI_MISO',25:'NC',26:'NC',27:'GPIO7',28:'GPIO7',29:'I2C_SDA',30:'I2C_SCL',31:'NC',32:'GND',33:'EP'}
def mk(n,P):
    k=len(P); half=(k+1)//2; top=round((half-1)/2)*2.54; f='(effects\n\t\t\t\t\t(font\n\t\t\t\t\t\t(size 1.27 1.27)\n\t\t\t\t\t)\n\t\t\t\t)'
    o=f'\t\t(symbol "HSM:{n}"\n\t\t\t(exclude_from_sim no)\n\t\t\t(in_bom yes)\n\t\t\t(on_board yes)\n'
    for a,v in(('Reference','U'),('Value',n),('Footprint',''),('Datasheet',''),('Description','')): o+=f'\t\t\t(property "{a}" "{v}"\n\t\t\t\t(at 0 0 0)\n\t\t\t\t{f}\n\t\t\t)\n'
    o+=f'\t\t\t(symbol "{n}_0_1"\n\t\t\t\t(rectangle\n\t\t\t\t\t(start -12.7 {top+2.54})\n\t\t\t\t\t(end 12.7 {top-half*2.54})\n\t\t\t\t\t(stroke\n\t\t\t\t\t\t(width 0.254)\n\t\t\t\t\t\t(type default)\n\t\t\t\t\t)\n\t\t\t\t\t(fill\n\t\t\t\t\t\t(type background)\n\t\t\t\t\t)\n\t\t\t\t)\n\t\t\t)\n\t\t\t(symbol "{n}_1_1"\n'
    for q,(num,nm) in enumerate(P.items()):
        l=q<half; y=top-(q if l else q-half)*2.54
        o+=f'\t\t\t\t(pin passive line\n\t\t\t\t\t(at {-15.24 if l else 15.24} {y:.2f} {0 if l else 180})\n\t\t\t\t\t(length 2.54)\n\t\t\t\t\t(name "{nm}"\n\t\t\t\t\t\t{f}\n\t\t\t\t\t)\n\t\t\t\t\t(number "{num}"\n\t\t\t\t\t\t{f}\n\t\t\t\t\t)\n\t\t\t\t)\n'
    return o+'\t\t\t)\n\t\t)\n'
NEW=mk('SE052F',SE)+mk('TPM_QFN32',QS)
exec(h)
def nc(p): out.append(f'\t(no_connect\n\t\t(at {p[0]} {p[1]})\n\t\t(uuid "{U()}")\n\t)\n')
def place(l,ref,val,fp,x,y,mpn,m,dnp='no'):
    p=sym(l,ref,val,fp,x,y,mpn,dnp=dnp,bom='no' if dnp=='yes' else 'yes')
    for n,q in p.items():
        t=m.get(int(n))
        if t is None: nc(q)
        else: label(t,q)
def two(l,ref,val,fp,x,y,mpn,a,b,dnp='no'):
    q=sym(l,ref,val,fp,x,y,mpn,dnp=dnp,bom='no' if dnp=='yes' else 'yes'); label(a,q['1']); label(b,q['2'])
text('Certified secure element: I2C0 on GPIO20/21, reset on GPIO22 (drive open-drain)',25.4,218.44)
place('HSM:SE052F','U6','SE052F2HN2/Z019HJ','Package_DFN_QFN:TQFN-20-1EP_4x4mm_P0.5mm_EP2.1x2.1mm',50.8,243.84,'SE052F2HN2/Z019HJ',{10:'o21',11:'o20',12:'+3V3',14:'o22',15:'SE_VDD',18:'SE_VDD',19:'GND',21:'GND'})
y=243.84
two('Device:R','R63','4.7k',R0,81.28,y,'0402WGF4701TCE','+3V3','o20'); two('Device:R','R64','4.7k',R0,96.52,y,'0402WGF4701TCE','+3V3','o21'); two('Device:R','R65','10k',R0,111.76,y,'0402WGF1002TCE','SE_VDD','o22')
two('Device:C','C45','22nF',C0,127.0,y,'0402B223K500NT','+3V3','GND'); two('Device:C','C46','22nF',C0,142.24,y,'0402B223K500NT','SE_VDD','GND')
text('UNFITTED: TPM 2.0 position for ST33KTPM2X or QVault TPM 185, I2C1 on GPIO26/27, reset GPIO28, interrupt GPIO29',182.88,218.44)
place('HSM:TPM_QFN32','U7','TPM 2.0 (not fitted)','Package_DFN_QFN:HVQFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm',208.28,248.92,'',{1:'+3V3',8:'+3V3',14:'+3V3',22:'+3V3',2:'GND',9:'GND',16:'GND',23:'GND',32:'GND',33:'GND',17:'o28',18:'o29',29:'o26',30:'o27',6:'TPM_I2C_SEL'},'yes')
for k,(r,v,b_) in enumerate((('R66','4.7k','o26'),('R67','4.7k','o27'),('R68','10k','o28'),('R70','10k','o29'))): two('Device:R',r,v,R0,238.76+k*15.24,y,'','+3V3',b_,'yes')
two('Device:R','R69','2.2k',R0,299.72,y,'','TPM_I2C_SEL','GND','yes')
for k,c in enumerate(('C47','C48','C49')): two('Device:C',c,'1uF' if k==0 else '100nF',C0,314.96+k*15.24,y,'','+3V3','GND','yes')
i=s.index('\n\t(symbol\n')+1; s=s[:i]+''.join(out)+s[i:]
s=s.replace('(paper "A3")','(paper "A2")')
open(P,'w').write(s)
import json; json.dump(paths,open('/tmp/kc/paths3.json','w'))
