"""Draws diagrams/power.svg, diagrams/buses.svg and diagrams/clock.svg. The connections come from kicad/HSM5a.kicad_pcb, read by hand: change both together."""
from html import escape as e
W=860; INK='#1c2430'; MUT='#566070'
def box(x,y,w,h,title,lines=(),fill='#fff',stroke='#8a94a3',dash=False):
    n=1+len(lines); y0=y+h/2-(n-1)*13+7
    s=f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{fill}" stroke="{stroke}" stroke-width="2.5"{" stroke-dasharray=\"8 6\"" if dash else ""}/>'
    s+=f'<text x="{x+w/2}" y="{y0}" class="t">{e(title)}</text>'
    for i,l in enumerate(lines): s+=f'<text x="{x+w/2}" y="{y0+26*(i+1)}" class="s">{e(l)}</text>'
    return s
def line(pts,c,w=5,dash=False,arrow=''):
    return f'<polyline points="{" ".join(f"{a},{b}" for a,b in pts)}" fill="none" stroke="{c}" stroke-width="{w}" stroke-linejoin="round"{" stroke-dasharray=\"9 7\"" if dash else ""}{arrow}/>'
def head(x,y,c,d='r'):
    p={'r':[(x,y),(x-14,y-8),(x-14,y+8)],'d':[(x,y),(x-8,y-14),(x+8,y-14)],'l':[(x,y),(x+14,y-8),(x+14,y+8)]}[d]
    return f'<polygon points="{" ".join(f"{a},{b}" for a,b in p)}" fill="{c}"/>'
def txt(x,y,s,c=INK,cls='l',a='start'): return f'<text x="{x}" y="{y}" class="{cls}" fill="{c}" text-anchor="{a}">{e(s)}</text>'
def save(name,h,title,body):
    css='text{font-family:"DejaVu Sans",Arial,sans-serif}.h{font-size:30px;font-weight:700}.t{font-size:21px;font-weight:700;text-anchor:middle;fill:#1c2430}.s{font-size:18px;text-anchor:middle;fill:#3c4654}.l{font-size:19px;font-weight:700}.p{font-size:17px}'
    open(f'diagrams/{name}.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {h}" width="{W}" height="{h}"><style>{css}</style><rect width="{W}" height="{h}" fill="#fff"/>{txt(24,46,title,cls="h")}{body}</svg>')

# ---- power
R5='#c2410c'; R3='#1d4ed8'; SW='#7c3aed'; b=''
b+=box(24,80,240,78,'USB-C socket',['5 V in'],'#fff3ea',R5)
b+=line([(264,119),(306,119)],R5)+head(320,119,R5)+box(320,80,200,78,'F1 fuse',['500 mA'],'#fff3ea',R5)
b+=line([(520,119),(562,119)],R5)+head(576,119,R5)+box(576,80,260,78,'U2 AP2112K',['5 V to 3.3 V'],'#fff3ea',R5)
b+=line([(706,158),(706,196),(70,196),(70,1200)],R3,9)+txt(110,184,'3.3 V main line',R3)
rows=[('U1 STM32U5A5',['main chip']),('U7 W25Q512JV',['64 MB flash']),('U3 M95P08',['backup copy A']),('U4 M95P08',['backup copy B']),('U6 SE052F',['security chip']),('U8 MAX3232',['RS-232 converter']),('Screen and keypad',['through J4 or J7'])]
y=226
for i,(t,l) in enumerate(rows):
    b+=line([(70,y+36),(146,y+36)],R3)+head(160,y+36,R3)+box(160,y,300,72,t,l,'#eef4ff',R3)
    if i==0: b+=line([(460,y+36),(536,y+36)],'#0f766e')+head(550,y+36,'#0f766e')+box(550,y,286,72,'L1, about 1.1 V',['for its own core only'],'#e9f8f5','#0f766e')
    if i==5: b+=line([(460,y+36),(536,y+36)],'#0f766e')+head(550,y+36,'#0f766e')+box(550,y,286,72,'RS-232 levels',['made inside U8'],'#e9f8f5','#0f766e')
    y+=94
y+=6
for n,u in ((1,'U9'),(2,'U10')):
    b+=line([(70,y+40),(146,y+40)],R3)+head(160,y+40,R3)+box(160,y,300,80,f'{u} TPS2553 switch',['about 270 mA limit'],'#f5efff',SW)
    b+=line([(460,y+40),(536,y+40)],SW)+head(550,y+40,SW)+box(550,y,286,80,f'Socket {n}',['W72 plug-in board'],'#f5efff',SW,True); y+=104
b+=txt(160,y+14,'PC9 turns both socket switches on together. Off by default.',SW,'p')
b+=line([(70,y+64),(146,y+64)],R3)+head(160,y+64,R3)+box(160,y+34,676,60,'Lights, pull-up resistors, debug header J2',[],'#eef4ff',R3)
b=b.replace('70,1200',f'70,{y+64}')
b+=txt(24,y+134,'Ground is one shared layer under everything, so it is not drawn.',MUT,'p')
b+=txt(24,y+160,'The coin cell is separate from this line. It has its own diagram.',MUT,'p')
save('power',y+184,'"Large": power',b)

# ---- buses
C=dict(usb='#c2410c',ser='#a16207',i2c='#0f766e',spi='#1d4ed8',fl='#be185d',sl='#7c3aed',io='#566070'); b=''; X0,X1,X2=200,530,836
rows=[('usb','USB, high speed','PA11, PA12','USB-C socket',['to the PC, through U5'],1),
('ser','Serial (USART1)','PA9 out, PA10 in','U8 MAX3232',['to the RJ45 jack, J3'],1),
('fl','4-lane flash bus (OCTOSPI)','PB1 PB0 PA7 PA6, PA3, PA2','U7 W25Q512JV',['64 MB encrypted storage'],1),
('spi','SPI2','PB10, PC2, PC3, PC0','U3 M95P08',['backup copy A'],1),
('spi','SPI3','PC10, PC11, PC12, PD2','U4 M95P08',['backup copy B'],1),
('i2c','I2C2, and reset','PB13, PB14, PC6','U6 SE052F',['security chip'],1),
('i2c','I2C1','PB6, PB7','Screen',['on J4 or the keypad board'],1)]
y=82; H=92; top=y
for k,n,p,t,l,_ in rows:
    c=C[k]; m=y+36
    b+=line([(X0+14,m),(X1-14,m)],c,6)+head(X1,m,c)+head(X0,m,c,'l')+txt(X0+22,m-12,n,c)+txt(X0+22,m+26,p,MUT,'p')+box(X1,y,X2-X1,72,t,l,'#fff',c)
    if t.startswith('Screen'): sy=m
    y+=H
# sockets
y+=16; c=C['sl']; s1,s2=y,y+130
b+=box(X1+20,s1,X2-X1-20,104,'Socket 1, J5',['NXP W72 board','post-quantum keys'],'#f5efff',c,True)+box(X1+20,s2,X2-X1-20,104,'Socket 2, J6',['second W72, or empty'],'#f5efff',c,True)
b+=line([(X0+14,s1+117),(500,s1+117)],c,8)+head(X0,s1+117,c,'l')+line([(500,s1+76),(500,s2+28)],c,8)+line([(500,s1+76),(X1+6,s1+76)],c,8)+head(X1+20,s1+76,c)+line([(500,s2+28),(X1+6,s2+28)],c,8)+head(X1+20,s2+28,c)
b+=txt(X0+22,s1+104,'SPI1, shared',c)+txt(X0+22,s1+142,'PA5, PB4, PB5',MUT,'p')+txt(X0+22,s1+164,'and ready line PB3',MUT,'p')
b+=line([(X0,s1+34),(X1+6,s1+34)],c,3)+head(X1+20,s1+34,c)+txt(X0+22,s1+24,'Select 1, PA4',c,'p')
b+=line([(X0,s2+76),(X1+6,s2+76)],c,3)+head(X1+20,s2+76,c)+txt(X0+22,s2+66,'Select 2, PB2',c,'p')
g=C['i2c']
b+=line([(X2,sy),(850,sy),(850,s2+52),(X2,s2+52)],g,3,True)+line([(850,s1+52),(X2,s1+52)],g,3,True)
y=s2+124
for n,p,t,l in (('Buttons and lights','10 pins, no bus','Keypad board, J7',['0 to F, APPROVE, lights','case switch apart, PC13']),('Debug','PA13, PA14','Header J2',['first loading only'])):
    h=94 if n[0]=='B' else 72; m=y+h/2; c=C['io']
    b+=line([(X0,m),(X1-14,m)],c,3)+head(X1,m,c)+txt(X0+22,m-12,n,c)+txt(X0+22,m+26,p,MUT,'p')+box(X1,y,X2-X1,h,t,l,'#fff',c); y+=h+20
b+=f'<rect x="24" y="{top}" width="{X0-24}" height="{y-20-top}" rx="12" fill="#eef1f5" stroke="{INK}" stroke-width="3"/>'
cy=(top+y)/2
for i,(s,cl) in enumerate((('U1','t'),('STM32','t'),('U5A5','t'),('main chip','s'),('4 MB flash','s'),('2.5 MB RAM','s'))): b+=f'<text x="{(24+X0)/2}" y="{cy-60+i*30}" class="{cl}">{s}</text>'
b+=txt(24,y+16,'Dashed green: I2C from the screen to the sockets. It is off unless you',MUT,'p')+txt(24,y+40,'join JP3 and JP4 with solder.',MUT,'p')
save('buses',y+62,'"Large": chips and buses',b)

# ---- clock and battery
b=''; CB='#047857'; CK='#b45309'
b+=box(24,80,250,78,'BT1 CR2032',['3 V coin cell'],'#ecfdf5',CB)+line([(274,119),(306,119)],CB)+head(320,119,CB)+box(320,80,200,78,'R47, 1 k\u03a9',['limits current'],'#ecfdf5',CB)
b+=box(24,186,496,60,'3.3 V main line, when plugged in',[],'#eef4ff',R3)
b+=line([(520,119),(562,119)],CB)+head(576,119,CB)+line([(520,216),(562,216)],R3)+head(576,216,R3)+box(576,80,260,166,'D4 BAT54C',['two diodes: the','higher one wins,','the cell is never','charged'],'#fff',INK)
b+=line([(706,246),(706,304)],CB,8)+head(706,316,CB,'d')+txt(690,288,'battery pin, VBAT',CB,a='end')
b+=box(330,316,506,150,'U1, the always-on part',['date and time','case switch watch, PC13','small memory that a break-in can wipe'],'#ecfdf5',CB)
b+=box(330,486,506,96,'U1, the rest of the main chip',['processor, USB, all buses'],'#eef1f5',INK)
b+=box(24,346,220,90,'Y2 crystal',['32.768 kHz'],'#fff7ed',CK)+line([(244,391),(316,391)],CK)+head(330,391,CK)+txt(250,376,'PC14',MUT,'p')+txt(250,418,'PC15',MUT,'p')
b+=box(24,490,220,90,'Y1 crystal',['16 MHz'],'#fff7ed',CK)+line([(244,535),(316,535)],CK)+head(330,535,CK)+txt(250,520,'PH0',MUT,'p')+txt(250,562,'PH1',MUT,'p')
b+=txt(24,622,'Unplugged, only the green part keeps running, from the coin cell.',MUT,'p')+txt(24,646,'U1 makes the clock for every SPI, flash and I2C bus. Each W72 has its own.',MUT,'p')
save('clock',670,'"Large": clock and coin cell',b)
