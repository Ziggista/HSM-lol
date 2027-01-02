import re,sys
def tok(s):
    for m in re.finditer(r'"((?:\\.|[^"\\])*)"|([()])|([^\s()"]+)',s):
        yield ('s',m.group(1)) if m.group(1) is not None else (('p',m.group(2)) if m.group(2) else ('a',m.group(3)))
def parse(s):
    st=[[]]
    for k,v in tok(s):
        if k=='p' and v=='(':st.append([])
        elif k=='p':
            x=st.pop();st[-1].append(x)
        else: st[-1].append(v)
    return st[0][0]
def kids(n,name): return [c for c in n if isinstance(c,list) and c and c[0]==name]
if __name__=='__main__':
    b=parse(open(sys.argv[1]).read())
    print([c for c in b if isinstance(c,list) and c[0] in('version','generator_version','general')])
    print('layers',[ (l[1],l[2]) for l in kids(b,'layers')[0][1:] if '.Cu' in l[1]])
    pts=[]
    for g in b:
        if isinstance(g,list) and g[0].startswith('gr_') and ['layer','Edge.Cuts'] in g:
            for k in('start','end','mid'):
                for p in kids(g,k): pts.append((float(p[1]),float(p[2])))
    if pts: print('size',max(p[0] for p in pts)-min(p[0] for p in pts),max(p[1] for p in pts)-min(p[1] for p in pts))
    ws=sorted({float(kids(s,'width')[0][1]) for s in kids(b,'segment')});print('widths',ws)
    print('vias',{(kids(v,'size')[0][1],kids(v,'drill')[0][1]) for v in kids(b,'via')})
    for f in kids(b,'footprint'):
        pr={p[1]:p[2] for p in kids(f,'property') if len(p)>2}
        for t in kids(f,'fp_text'): pr.setdefault({'reference':'Reference','value':'Value'}.get(t[1],t[1]),t[2])
        print(pr.get('Reference'),'|',pr.get('Value'),'|',f[1],'|',kids(f,'layer')[0][1],'|',[c for c in kids(f,'attr')],'|',{k:v for k,v in pr.items() if any(w in k.upper() for w in('LCSC','MPN','JLC','PART'))})
