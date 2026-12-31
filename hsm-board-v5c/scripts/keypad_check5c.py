"""Works out, from the exported netlist, what the main chip would read for every key and every pair of keys on the front panel.
python3 keypad_check5c.py <main board netlist> <key board netlist>. A model of the wiring and diodes, not a test of hardware."""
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
pole=lambda i:(m['SW4',str(i)],m['SW4',str(17-i)]); through=dict(pole(i) for i in range(1,5))   # switches 1 to 4 on
on=lambda n:through.get(n,n)
wire={p['J1',str(i)]:on(m['J7',str(i)]) for i in range(1,13)}   # pin for pin across the join
pin={v:k[1] for k,v in m.items() if k[0]=='U1'}
key={name[r]:(wire[p[r,'1']],wire[p[r,'2']]) for r,n in p if r[:2]=='SW' and r!='SW1' and n=='1'}; app=key.pop('APPROVE')
di=[]   # (anode, cathode): BAV99 is pin 1 to pin 3 to pin 2
for d in('D5','D6','D7'): di+=[(on(m[d,'1']),on(m[d,'3'])),(on(m[d,'3']),on(m[d,'2']))]
key['ARM']=pole(5)   # switch 5, zeroise arm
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
print(len(key),'places, 20 keys and ARM, each read as one place of its own'); bad=[(a,b) for a,b in combinations(key,2) if scan([a,b])!=one[a]|one[b]]
print(len(list(combinations(key,2))),'pairs, misread:',len(bad)); g=sum(scan(t)!=frozenset().union(*(one[k] for k in t)) for t in combinations(key,3)); print('three at once, misread:',g)
print('APPROVE:',app,'U1 pin',pin[app[0]]); print({n:pin[n] for n in C+R+['LED','SCR_SCL','SCR_SDA']})
arm=one['ARM']; K=[k for k in key if k!='ARM']; assert arm=={('B','COL3','ROW4')},arm
print('ARM reads as',set(arm),'and three keys at once that look like it:',sum(bool(scan(t)&arm) for t in combinations(K,3)),'; its wires on the key board:',[i for i in range(1,13) if m['J7',str(i)]==pole(5)[0]])
off={x for i in range(1,5) for x in pole(i)[:1]}; hot={'COL1','COL2','KD3A','BTN_OK'}   # switches 1 to 4 off: no join is left between these and the row's column and OK pins
print('switched off, column or OK pins of the row still on the chip side:',[i for i in (2,3,4,5,6,11) if m['J7',str(i)] in hot])
