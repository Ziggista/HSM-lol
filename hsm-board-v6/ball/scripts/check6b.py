"""Compare KiCad's ball map for the STM32H7S3L8H6H with ST's: the text of data sheet DS14359 rev 7, table 21, column "TFBGA225 HEXA SMPS".
Usage: python3 check6b.py <data sheet as text> <MCU_ST_STM32H7.kicad_sym or the single symbol>"""
import re,sys; sys.path.insert(0,'tools')
from k import parse,kids
q=next(z for z in kids(parse(open(sys.argv[2]).read()),'symbol') if z[1]=='STM32H7S3L8HxH'); sym={}
for u in kids(q,'symbol'):
    for p in kids(u,'pin'): sym[kids(p,'number')[0][1]]=kids(p,'name')[0][1]
T=open(sys.argv[1]).read().replace('\\',''); ds={}
cell=r'(?:[A-HJ-NPR][0-9]{1,2}|[0-9]{1,3}|-)'
for l in T.split('\n'):
    l=re.sub(r'\b([A-HJ-NPR][0-9]) ([0-9])(?= )',lambda m:m[1]+m[2] if int(m[1][1:]+m[2])<=15 else m[0],l)
    m=re.search(r'((?:'+cell+r' ){15})\s*([A-Z][A-Za-z0-9_+-]*)',l)
    if not m: continue
    b=m[1].split()[11]
    if re.match(r'[A-R]\d',b): ds[b]=m[2]
n=lambda s:re.sub(r'[_-].*','',s).replace('VREF+','VREFP')
bad=[(b,sym.get(b),ds[b]) for b in ds if n(sym.get(b,''))!=n(ds[b])]
print('balls in the symbol',len(sym),'read from the data sheet',len(ds),'different',len(bad),bad[:40]); print('not read',sorted((b,sym[b]) for b in sym if b not in ds))
