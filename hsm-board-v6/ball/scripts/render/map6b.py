"""Rev C's map.py for the family 6 ball board. Draws the board's paths in solid colours over its rendered picture, with a legend. python3 map6b.py <top render> <JSON from rev C's dump.py with 115 for the lower edge> <out.png>
The render is a straight view from above. The board's four edges in it give the scale."""
import sys,json,math,re
import numpy as np
from PIL import Image,ImageDraw,ImageFont,ImageEnhance
W,H=90.0,55.0
G=[  # name, what it carries, colour, nets
('32 MB working memory','The program, not encrypted but checked. 16 data lines, 50 MHz','#FF9EE0',r'M_.*'),
('64 MB flash','Program, encrypted keys and records. 4 data lines, 50 MHz','#FF7A00',r'F_.*'),
('Backup chips A and B','The same again, twice. One SPI bus each, 6.25 MHz','#FFD400',r'[AB]_(CS|SCK|MISO|MOSI)|U[34]_HOLD|BK_W'),
('SE052F secure chip','PIN check, store key, newest state. Encrypted I2C link','#FF2FA0',r'SE_.*'),
('PC USB','Requests in, signatures and certificates out. 480 Mbit/s','#2F80FF',r'USB_D[PM]'),
('Serial console','Typed commands, answers, certificates. 115,200 bits/s','#00D5F5',r'SER_D[PM]|CH_[TR]X|SER_[TR]X'),
('Screen and light chip','Text to show, light patterns, switch readings. I2C','#8BE000',r'SCR_S.*|SPARE'),
('Keys','Key presses, PIN digits included. Scanned wires','#FFFFFF',r'ROW.|K?COL.|K\d[AB]|KD3A'),
('APPROVE and zeroise','Your yes to a request, the wipe switch, APPROVE lights','#FF2D2D',r'K?BTN_OK|ZERO|AP_LIT|KEY_LED|LA'),
('W72 second chip','Wired, but today\'s firmware does not use it. SPI','#A259FF',r'W_(CS|SCK|MISO|MOSI|IRQ|RST|NMI)'),
('Debug and loading','Debug access to both processors, trace, reset, boot','#00B894',r'SW(CLK|DIO|O)|W_(DIO|CLK|BOOT|LDR)|NRST|BOOT0'),
('Clocks, coin cell, case','Timing, battery feed, case open or closed','#C9A27A',r'OSC.*|LSE.*|BATT.*|VBAT|CASE'),
('Lights and settings','On or off only: lights, W72 power, spare switch','#8FA3B8',r'L\d|LK\d|LED|L[GRWP]|W72_EN|W72_G|SET7'),
('Power','No data. 5 V in, 3.3 V, 1.8 V, chip supplies','#B5532A',r'\+3V3|1V8|VBUS.*|W72_3V3|VCORE|SW12|SW33|FB33|W_CORE|W_SYS|W_X.|SCR_P.|CC\d|SER_CC\d'),
]
def group(n):
    for i,g in enumerate(G):
        if re.fullmatch(g[3],n): return i
im=Image.open(sys.argv[1]).convert('RGB'); a=np.asarray(im).astype(int); d=json.load(open(sys.argv[2]))
# board edges: solder mask is much greener than blue, the background is bluish
g=(a[:,:,1]>a[:,:,2]+8); cols=np.where(g.mean(0)>.25)[0]; rows=np.where(g.mean(1)>.25)[0]
x0,x1,y0,y1=cols[0],cols[-1]+1,rows[0],rows[-1]+1; s=(x1-x0)/W; print('scale px/mm',round(s,3),round((y1-y0)/H,3)); assert abs(s-(y1-y0)/H)<.01*s
px=lambda x,y:(x0+x*s,y1-y*s)
m=int(2.2*s); base=ImageEnhance.Brightness(ImageEnhance.Color(im).enhance(.25)).enhance(.62)
miss=sorted({t[1] for t in d['tracks'] if t[1] not in('GND','') and group(t[1]) is None}); assert not miss,miss
SS=2; big=base.resize((base.width*SS,base.height*SS),Image.LANCZOS); D=ImageDraw.Draw(big); P=lambda x,y:tuple(v*SS for v in px(x,y))
use={i:0 for i in range(len(G))}
def seg(t,c,w):
    p,q=P(t[2],t[3]),P(t[4],t[5]); D.line([p,q],fill=c,width=int(round(w))); [D.ellipse([u-w/2,v-w/2,u+w/2,v+w/2],fill=c) for u,v in(p,q)]
order=sorted((t for t in d['tracks'] if t[0]!='via' and t[1]!='GND'),key=lambda t:(t[0]!='B.Cu',-group(t[1])))
for lay in('B.Cu','F.Cu'):
    L=[t for t in order if t[0]==lay]
    for t in L: seg(t,'#0B0F14',(max(t[6],.22)+.14)*s*SS)
    for t in L: i=group(t[1]); use[i]+=1; seg(t,G[i][2],max(t[6],.22)*s*SS)
assert not {t[0] for t in d['tracks']}-{'via','F.Cu','B.Cu'}
for n,X0,Y0,X1,Y1,r in d['pads']:
    i=group(n)
    if i is not None and n not in('+3V3','W72_3V3'): D.rectangle([*P(min(X0,X1),max(Y0,Y1)),*P(max(X0,X1),min(Y0,Y1))],fill=G[i][2])
for t in d['tracks']:
    i=group(t[1]) if t[0]=='via' else None
    if i is not None: u,v=P(t[2],t[3]); r=.3*s*SS; D.ellipse([u-r,v-r,u+r,v+r],fill=G[i][2]); r=.13*s*SS; D.ellipse([u-r,v-r,u+r,v+r],fill='#0B0F14')
im=big.resize(base.size,Image.LANCZOS); D=ImageDraw.Draw(im)
F=lambda k,b=True:ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans%s.ttf'%('-Bold' if b else ''),int(k*s))
def lum(c): r,g_,b=(int(c[i:i+2],16) for i in(1,3,5)); return .3*r+.59*g_+.11*b
def badge(x,y,i,r): D.ellipse([x-r,y-r,x+r,y+r],fill=G[i][2],outline='#0B0F14',width=max(2,int(r*.14))); D.text((x,y),str(i+1),font=F(r*1.15/s),fill='#0B0F14' if lum(G[i][2])>110 else '#FFFFFF',anchor='mm')
put=[]
for t,r in(('MAIN CHIP','U1'),('32 MB MEMORY','U13'),('64 MB FLASH','U7'),('W72','U10'),('SE052F','U6'),('BACKUP A','U3'),('BACKUP B','U4'),('SERIAL CHIP','U8'),('LIGHT CHIP','U12'),('COIN CELL','BT1')):
    B=[p for p in d['pads'] if p[5]==r]; x=(min(p[1] for p in B)+max(p[3] for p in B))/2; y=(min(p[2] for p in B)+max(p[4] for p in B))/2
    f=F(.95); w=D.textbbox((0,0),t,font=f); u,v=px(x,y); D.rounded_rectangle([u-w[2]/2-.4*s,v-.85*s,u+w[2]/2+.4*s,v+.85*s],radius=.4*s,fill='#0B0F14'); D.text((u,v),t,font=f,fill='#FFFFFF',anchor='mm'); put+=[(x-3,y),(x-1,y),(x+1,y),(x+3,y)]
# one number on each colour's longest stretch, away from the numbers already placed
for i in range(len(G)):
    c=sorted((t for t in order if group(t[1])==i),key=lambda t:-math.dist(t[2:4],t[4:6]))
    mid=[((t[2]+t[4])/2,(t[3]+t[5])/2) for t in c]
    k=next((q for q in mid if all(math.dist(q,o)>2.6 for o in put)),None)
    if k: put.append(k); badge(*px(*k),i,.95*s)
im=im.crop((x0-m,y0-m,x1+m,y1+m)); rowh=int(3.7*s); n=(len(G)+1)//2; top=int(6.2*s); gap=int(1.2*s); foot=int(4.6*s)
out=Image.new('RGB',(im.width,im.height+top+gap+n*rowh+foot),'#0B0F14'); out.paste(im,(0,top)); D=ImageDraw.Draw(out)
D.text((2*s,1.1*s),'Family 6 ball board: what travels on each path',font=F(2.1),fill='#FFFFFF'); D.text((2*s,4.0*s),'Front and back paths, seen through the parts from above',font=F(1.25,0),fill='#C8D0DA')
for i,g in enumerate(G):
    x=2.4*s+(i//n)*(im.width/2-.6*s); y=top+gap+im.height+(i%n+.55)*rowh; badge(x+1.0*s,y,i,1.15*s)
    D.text((x+2.8*s,y-.8*s),g[0],font=F(1.25),fill='#FFFFFF',anchor='lm'); D.text((x+2.8*s,y+.8*s),g[1],font=F(1.0,0),fill='#C8D0DA',anchor='lm')
    assert D.textlength(g[1],font=F(1.0,0))<im.width/2-5*s,g[0]
D.text((2*s,out.height-foot+1.0*s),'Not drawn: ground, and the two inner layers that spread ground, 3.3 V and 1.8 V under the board.',font=F(1.0,0),fill='#C8D0DA')
D.text((2*s,out.height-foot+2.7*s),'A drawing from the design files. No board has been built.',font=F(1.0,0),fill='#C8D0DA')
out.save(sys.argv[3],optimize=True); print(out.size,{G[i][0]:k for i,k in use.items()})
