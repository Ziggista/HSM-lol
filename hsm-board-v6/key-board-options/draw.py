"""Draws options.svg: the five key board ideas, all at the same scale. Sketches, not board layouts."""
S=2.5; out=[]
def r(x,y,w,h,f,rx=1.5,st='none'): out.append(f'<rect x="{x*S:.1f}" y="{y*S:.1f}" width="{w*S:.1f}" height="{h*S:.1f}" rx="{rx*S:.1f}" fill="{f}" stroke="{st}"/>')
def t(x,y,s,sz,f='#1b1f24',b=400,a='middle'): out.append(f'<text x="{x*S:.1f}" y="{y*S:.1f}" font-size="{sz*S:.1f}" fill="{f}" font-weight="{b}" text-anchor="{a}">{s}</text>')
K=['7 8 9 F BACK','4 5 6 E UP','1 2 3 D DOWN','0 A B C ENTER']
def pad(ox,oy,W,H,pitch,cap,title,sub,pcb='#1f5c3a',capf='#e9e7e2',plate=False):
    t(ox+W/2,oy-9,title,4.6,b=700); t(ox+W/2,oy-3.5,sub,3.5,'#57606a'); r(ox,oy,W,H,pcb,3)
    x0=ox+(W-5*pitch)/2; y0=oy+H-4*pitch-2.5
    for j,row in enumerate(K):
        for i,k in enumerate(row.split()):
            cx=x0+pitch*(i+.5); cy=y0+pitch*(j+.5)
            if plate:
                out.append(f'<circle cx="{cx*S:.1f}" cy="{(cy+1.8)*S:.1f}" r="{1.75*S:.1f}" fill="#b9bec4"/>'); t(cx,cy-2,k,2.9 if len(k)<2 else 2.3,'#fff',700)
            else:
                r(cx-cap/2,cy-cap/2,cap,cap,capf); t(cx,cy+1.3,k,4.2 if len(k)<2 else min(3,cap/5.2),b=700)
    ax=x0+pitch*3.5; ay=y0-pitch*.5-(1 if cap<16 else 0)
    if plate:
        r(ax-5.5,ay-5.5,11,11,'#d9480f'); t(ax,ay+.8,'APPROVE',2.3,'#fff',700)
    else: r(ax-cap/2,ay-cap/2,cap,cap,'#d9480f'); t(ax,ay+.9,'APPROVE',min(3,cap/5.4),'#fff',700)
    out.append(f'<circle cx="{(ax-pitch*.9)*S:.1f}" cy="{ay*S:.1f}" r="{1.3*S:.1f}" fill="#ff6b6b"/>')
pad(8,18,90,80,15,13,'1. Soft-click buttons','about 90 x 80 mm, factory fitted')
pad(206,18,100,98,19.05,18,'3. Full-size switches','100 x 98 mm, already drawn')
# membrane
ox,oy=116,18; W,H=73,85
t(ox+W/2,oy-9,'2. Ready-made stick-on pad',4.6,b=700); t(ox+W/2,oy-3.5,'73 x 85 mm, 1 mm thick',3.5,'#57606a'); r(ox,oy,W,H,'#7ddba0',2)
for j,row in enumerate(['F1 F2 # *','1 2 3 &#8593;','4 5 6 &#8595;','7 8 9 Esc','&#8592; 0 &#8594; Ent']):
    for i,k in enumerate(row.split()):
        red=i==3 and j in(0,3,4) or (j==0 and i==2); f='#e5484d' if red else '#ffd60a' if j==0 else '#fff'
        r(ox+5+16.3*i,oy+7+15*j,14,11.5,f,1.5); t(ox+12+16.3*i,oy+14.4+15*j,k,4,b=700)
pad(8,142,100,98,19.05,18,'4. Low-profile switches','100 x 98 mm, lower switches',capf='#cfd6de')
pad(126,142,90,67,12.7,0,'5. Pocket pad','about 90 x 67 mm, printed front plate',pcb='#17191c',plate=True)
r(240,142,50,1,'#1b1f24',0); t(265,148,'50 mm',3.5)
t(240,158,'Sketches at one scale,',3.5,'#57606a',a='start'); t(240,163,'not board layouts.',3.5,'#57606a',a='start')
W,H=326*S,246*S
open('options.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:.0f} {H:.0f}" font-family="Helvetica,Arial,sans-serif"><rect width="100%" height="100%" fill="#fff"/>'+''.join(out)+'</svg>\n')
