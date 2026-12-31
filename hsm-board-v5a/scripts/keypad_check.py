"""Works out, from the two exported netlists, what the main chip would read for every key and every pair of keys on the front panel.
python3 keypad_check.py <main board netlist> <keypad netlist>. A model of the wiring and diodes, not a test of hardware."""
import sys,os; sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'tools')); sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from itertools import combinations
from k import parse,kids
def load(f):
    r={}
    for n in kids(kids(parse(open(f).read()),'nets')[0],'net'):
        for q in kids(n,'node'): r[kids(q,'ref')[0][1],kids(q,'pin')[0][1]]=kids(n,'name')[0][1].lstrip('/')
    vals={kids(c,'ref')[0][1]:kids(c,'value')[0][1] for c in kids(kids(parse(open(f).read()),'components')[0],'comp')}
    return r,vals
m,_=load(sys.argv[1]); p,name=load(sys.argv[2])
wire={}   # panel net -> main net, through the cable, pin to pin
for i in range(1,21):
    a,b=m.get(('J7',str(i))),p.get(('J1',str(i)))
    if b is None or b.startswith('unconnected'): continue
    assert wire.setdefault(b,a)==a,(b,a)
print('cable:',{b:a for b,a in wire.items() if a!=b} or 'every signal has the same name on both boards')
pin={v:k[1] for k,v in m.items() if k[0]=='U1'}
key={name[r]:(wire[p[r,'1']],wire[p[r,'2']]) for r,n in p if r[:2]=='SW' and n=='1'}; app=key.pop('APPROVE')
di=[]   # (anode, cathode): BAV99 is pin 1 to pin 3 to pin 2
for d in('D5','D6','D7'): di+=[(m[d,'1'],m[d,'3']),(m[d,'3'],m[d,'2'])]
def low(start,down):
    s={start}
    while 1:
        t=set(s)
        for k in down:
            if s&set(key[k]): t|=set(key[k])
        t|={a for a,c in di if c in s}
        if t==s: return s
        s=t
C=['COL1','COL2','COL3']; R=['ROW1','ROW2','ROW3','ROW4']
def scan(down): return frozenset([('A',c,r) for c in C for r in low(c,down)&set(R)]+[('B',c,r) for r in R for c in low(r,down)&set(C)])
one={k:scan([k]) for k in key}; assert all(len(v)==1 for v in one.values()),one; assert len(set(one.values()))==len(key)
print(len(key),'keys, each read as one place of its own'); bad=[(a,b) for a,b in combinations(key,2) if scan([a,b])!=one[a]|one[b]]
print(len(list(combinations(key,2))),'pairs, misread:',len(bad)); g=sum(scan(t)!=frozenset().union(*(one[k] for k in t)) for t in combinations(key,3)); print('three at once, misread:',g)
print('APPROVE:',app,'U1 pin',pin[app[0]]); print({n:pin[n] for n in C+R+['LED','SCR_SCL','SCR_SDA']})
