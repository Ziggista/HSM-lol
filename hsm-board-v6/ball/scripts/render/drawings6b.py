"""Writes the draw.io drawings for how-it-runs.md. python3 drawings6b.py OUTDIR, then export each from draw.io as an editable SVG."""
import sys,os
from xml.sax.saxutils import quoteattr as q
INK='#1f2937'
C={'n':('#ffffff','#555555'),'b':('#cfe2fa','#2050a0'),'g':('#cdebd2','#1f7a35'),'r':('#f8cfcf','#a32020'),'y':('#fdeebf','#a87a10'),'x':('#eeeeee','#888888'),'p':('#efe9fb','#8f7cc4')}
class Dia:
    def __init__(s,name,title): s.n=name; s.c=[]; s.i=1; s.t=title
    def cell(s,v,st,x,y,w,h,extra=''):
        s.i+=1; s.c.append(f'<mxCell id="c{s.i}" value={q(v)} style={q("html=1;whiteSpace=wrap;fontFamily=Helvetica;fontColor="+INK+";"+st)} vertex="1" parent="1"><mxGeometry x="{x}" y="{y}" width="{w}" height="{h}" as="geometry"/></mxCell>'); return f'c{s.i}'
    def box(s,x,y,w,h,v,k='n',st='',fs=13): f,l=C[k]; return s.cell(v,f'rounded=1;absoluteArcSize=1;arcSize=8;spacing=6;fontSize={fs};strokeWidth=1.4;fillColor={f};strokeColor={l};'+st,x,y,w,h)
    def text(s,x,y,w,h,v,fs=12,st=''): return s.cell(v,f'text;align=left;verticalAlign=middle;fontSize={fs};strokeColor=none;fillColor=none;'+st,x,y,w,h)
    def band(s,x,y,w,h,v): return s.cell(v,'rounded=0;align=left;spacingLeft=10;fontSize=13;fontStyle=1;fillColor=#39435a;strokeColor=none;fontColor=#ffffff;',x,y,w,h)
    def pane(s,x,y,w,h,v='',fill='#fafbfc'): return s.cell(v,f'rounded=0;verticalAlign=top;spacingTop=6;fontSize=14;fontStyle=1;fillColor={fill};strokeColor=#b4bac6;',x,y,w,h)
    def num(s,x,y,n): return s.cell(str(n),'ellipse;aspect=fixed;fontSize=11;fontStyle=1;fillColor=#39435a;strokeColor=#ffffff;fontColor=#ffffff;',x-11,y-11,22,22)
    def edge(s,a,b,v='',col='#333333',st='',pts=()):
        s.i+=1; p=''.join(f'<mxPoint x="{x}" y="{y}"/>' for x,y in pts); p=f'<Array as="points">{p}</Array>' if p else ''
        s.c.append(f'<mxCell id="c{s.i}" value={q(v)} style={q("edgeStyle=orthogonalEdgeStyle;rounded=1;html=1;endArrow=block;endFill=1;strokeWidth=1.4;fontFamily=Helvetica;fontSize=12;fontColor="+INK+";labelBackgroundColor=#ffffff;strokeColor="+col+";"+st)} edge="1" parent="1" source="{a}" target="{b}"><mxGeometry relative="1" as="geometry">{p}</mxGeometry></mxCell>')
    def line(s,x1,y1,x2,y2,col,both=True,st=''):
        s.i+=1; s.c.append(f'<mxCell id="c{s.i}" value="" style={q("html=1;endArrow=block;endFill=1;"+("startArrow=block;startFill=1;" if both else "")+f"strokeWidth=3;strokeColor={col};"+st)} edge="1" parent="1"><mxGeometry relative="1" as="geometry"><mxPoint x="{x1}" y="{y1}" as="sourcePoint"/><mxPoint x="{x2}" y="{y2}" as="targetPoint"/></mxGeometry></mxCell>')
    def save(s,out):
        open(os.path.join(out,s.n+'.drawio'),'w').write(f'<mxfile host="app.diagrams.net"><diagram id="{s.n}" name={q(s.t)}><mxGraphModel dx="1200" dy="900" grid="0" page="0" adaptiveColors="none" background="#ffffff"><root><mxCell id="0"/><mxCell id="1" parent="0"/>{"".join(s.c)}</root></mxGraphModel></diagram></mxfile>')
def title(d,w,sub): d.text(0,0,w,26,d.t,18,'fontStyle=1;'); d.text(0,26,w,20,sub,12,'fontColor=#555555;')
RED,GRN,AMB,BLU,GRY='#c62828','#1f8a3b','#d08a00','#2563c9','#999999'
def paths():
    d=Dia('data-paths','Ball board: what travels where, and who could read it on the wire'); W=1200; title(d,W,'Line colour says what a probe on that wire would get. Speeds are what the code sets; none has been measured on a board.')
    cx,cw=430,340; top=70
    d.pane(cx,top,cw,640,'Main chip, STM32H7S3 (400 MHz)')
    def L(y,h,t,k,lines):
        d.box(0,y,200,h,t,k); n=len(lines)
        for i,(c,v,both,st) in enumerate(lines):
            yy=y+h*(i+1)/(n+1)+(6 if n==1 else 3); d.line(*((cx,yy,200,yy) if both is None else (200,yy,cx,yy)),c,both,st); d.text(210,yy-32 if '<br>' in v else yy-19,210,30 if '<br>' in v else 17,v,11,'align=center;verticalAlign=bottom;')
    def R(y,h,t,k,lines):
        x=1000; d.box(x,y,200,h,t,k); n=len(lines)
        for i,(c,v,both,st) in enumerate(lines):
            yy=y+h*(i+1)/(n+1)+(6 if n==1 else 3); d.line(*((x,yy,cx+cw,yy) if both is None else (cx+cw,yy,x,yy)),c,both,st); d.text(cx+cw+10,yy-32 if '<br>' in v else yy-19,210,30 if '<br>' in v else 17,v,11,'align=center;verticalAlign=bottom;')
    L(70,88,'<b>Your PC</b><br>PC socket, USB 480 Mbit/s','b',[(BLU,'requests, signatures,<br>certificates, public keys',True,'')])
    L(176,88,'<b>A terminal</b><br>SERIAL USB socket, CH340C,<br>115,200 bits/s','b',[(BLU,'typed commands, answers,<br>certificates',True,'')])
    L(282,88,'<b>Keypad</b><br>4 rows by 3 columns, scanned','b',[(RED,'your PIN, key by key',False,'endArrow=block;')])
    L(388,88,'<b>APPROVE and switches</b><br>plain on or off wires','b',[(BLU,'your yes, the wipe switch',False,'')])
    L(494,88,'<b>Screen and lights</b><br>I2C, 100 kHz','b',[(BLU,'what you are asked to approve,<br>stars for a PIN',None,'')])
    d.box(0,600,200,110,'<b>Coin cell, clock, case switch</b><br>battery side of the chip','n'); d.line(200,664,cx,664,BLU,False); d.text(210,645,210,17,'time, case open or closed',11,'align=center;')
    R(70,88,'<b>32 MB working memory</b> (U13)<br>16 lines, 50 MHz both edges,<br>1.8 V','n',[(AMB,'the program: read by anyone,<br>run only after a hash check',True,'')])
    R(176,112,'<b>64 MB flash</b> (U7)<br>4 lines, 50 MHz','n',[(AMB,'signed program, at power-on',None,''),(GRN,'keys, PIN data, settings',True,'')])
    R(306,112,'<b>Backup A and B</b> (U3, U4)<br>4 MB each, an SPI bus each,<br>6.25 MHz. Switch 8 locks them','n',[(AMB,'signed program, if flash is bad',None,''),(GRN,'the same again',True,'')])
    R(436,112,'<b>SE052F secure chip</b> (U6)<br>I2C, 400 kHz. Counts PIN tries,<br>holds the store key','g',[(GRN,'PIN check, store key,<br>newest state, random numbers',True,'')])
    R(566,64,'<b>W72 second chip</b> (U10)<br>SPI, wired on the board','x',[(GRY,'not used by this firmware',True,'dashed=1;')])
    R(648,62,'<b>Debug pins</b>','x',[(GRY,'open until the chip is closed',True,'dashed=1;')])
    # inside
    x=cx+20; w=cw-40
    d.box(x,104,w,62,'<b>USB and serial handlers</b><br>interrupts: take bytes in, send bytes out','n'); 
    d.box(x,186,w,112,'<b>Code memory, 192 KB</b><br>the only place code runs from.<br>Core stays, other pieces come in from<br>outside, and each copy is hashed','y')
    d.box(x,318,w,128,'<b>Main and small memories, 424 KB</b><br>stack and variables. The only place where<br>a PIN or a private key is ever in the clear,<br>and a private key only after the right PIN','r')
    d.box(x,466,w,76,'<b>AES, hash and random units</b><br>a 32-byte hardware key that the program<br>can use but never read out of the chip','g')
    d.box(x,562,w,66,'<b>Flash, 64 KB</b><br>the loader, version floor, wipe mark','n')
    d.box(x,648,w,46,'Debug port, clock and case alarm','n')
    y=730
    for i,(c,t,ds) in enumerate(((RED,'Secret, in the clear',''),(AMB,'Readable, but signed and checked',''),(GRN,'Encrypted by the box',''),(BLU,'Readable, not secret',''),(GRY,'Not in use','dashed=1;'))):
        xx=(0,190,450,660,850)[i]; d.line(xx,y+10,xx+34,y+10,c,False,'endArrow=none;'+ds); d.text(xx+42,y,210,20,t,12)
    return d
def memory():
    d=Dia('memory-map','Ball board: where everything sits in memory'); title(d,1200,'Left: inside the chip. Right: the chips around it. Sizes are from the build of 1 January 2027.')
    d.band(0,60,590,24,'INSIDE THE CHIP: on no wire of the board'); d.band(610,60,590,24,'OUTSIDE: readable with probes')
    def col(x,y,t,parts,w=285):
        d.text(x,y,w,34,t,12,'verticalAlign=bottom;'); y+=38
        for h,v,k in parts: d.cell(v,f'rounded=0;fontSize=12;strokeWidth=1.2;fillColor={C[k][0]};strokeColor={C[k][1]};',x,y,w,h); y+=h
        return y
    col(0,90,'<b>Code memory, 192 KB</b><br>0x0000_0000. Code runs only here',[(26,'first 1 KB closed: catches null jumps','x'),(176,'<b>Core, 110.75 KB</b><br>always there<br><br>start-up, piece fetcher and hash check,<br>table of 297 piece hashes, interrupts,<br>the busiest small functions','y'),(112,'<b>Work area, 73.25 KB</b><br>pieces take turns here:<br>commands, ML-DSA, ML-KEM,<br>storage, screen','y'),(40,'<b>8 checked pages of constants, 8 KB</b>','y')])
    col(0,500,'<b>Flash, 64 KB</b><br>0x0800_0000. The loader runs from here',[(66,'<b>Loader, 48 KB</b><br>holds the signing public key','g'),(34,'Version floor, 8 KB','g'),(34,'Unfinished-wipe mark, 8 KB','g')])
    col(305,90,'<b>Main memory, 328 KB</b><br>0x2402_0000',[(130,'<b>Stack, 128 KB</b><br>grows down; running over the end<br>stops the chip<br><br>keys and working values of a<br>signature, cleared after use','r'),(224,'<b>Variables, 200 KB</b><br>0x2404_0000<br><br>key store in use, buffers for<br>commands and answers, screen,<br>USB, memory to hand out','r')])
    col(305,500,'<b>Small memories, 64 KB and 32 KB</b><br>0x2000_0000 and 0x3000_0000',[(134,'More variables<br><br><b>All variables together: 289 KB,<br>about 7 KB is free</b>','r')])
    col(610,90,'<b>32 MB working memory</b> (U13)<br>0x9000_0000, 1 MB of it in use',[(150,'<b>Program image, 884 KB of 1 MB</b><br>not encrypted<br><br>core (copied in once), 297 pieces,<br>166 pages of constants, signature','y'),(54,'Closed to the program.<br>Opens only while a piece is fetched','x'),(40,'31 MB not used','x')])
    yy=col(915,90,'<b>64 MB flash</b> (U7)<br>addresses from the start of the chip',[(50,'0 MB: <b>key store</b>, first part','g'),(62,'1 MB: <b>signed program image</b>','y'),(50,'2 MB: pages that name the newest<br>state, health records (readable)','n'),(50,'3 MB: <b>key store</b>, second part','g'),(50,'4 MB: a new program while it loads','y'),(40,'the rest: not used','x')])
    col(915,442,'<b>Backup A and backup B</b> (U3, U4)<br>4 MB each, same places as the flash',[(44,'0 MB: <b>key store</b>, first part','g'),(46,'1 MB: <b>signed program image</b>','y'),(46,'2 MB: newest-state pages, records','n'),(44,'3 MB: <b>key store</b>, second part','g')])
    col(610,442,'<b>SE052F secure chip</b> (U6)<br>reached only over its encrypted link',[(80,'PIN checks and counts of tries<br>key that opens the store<br>number and hash of the newest state','g')])
    y=690
    for i,(k,t) in enumerate((('y','Program: signed or hashed'),('r','Secrets can be here in the clear'),('g','Encrypted or locked away'),('x','Closed or not used'),('n','Readable, checked or only advice'))):
        d.cell('',f'rounded=0;fillColor={C[k][0]};strokeColor={C[k][1]};',i*240,y+4,24,14); d.text(i*240+32,y,205,22,t,12)
    return d
def power():
    d=Dia('power-on','From power-on to HSM ready'); title(d,1000,'Two programs run one after the other. The loader lets the firmware start only if everything checks out.')
    y=60; n=0
    def step(t,k='n',bad=None,h=54):
        nonlocal y,n; n+=1; b=d.box(30,y,520,h,t,k); d.num(30,y,n)
        if bad: e=d.box(640,y+ (h-40)/2,330,40,bad,'r',fs=12); d.edge(b,e,'if not','#a32020')
        y+=h+18; return b
    prev=None
    def chain(b):
        nonlocal prev
        if prev: d.edge(prev,b)
        prev=b
    d.band(0,y,1000,24,'LOADER: 48 KB in the chip\'s own flash'); y+=40
    chain(step('Close the window to the working memory. Start the watchdog: 16 seconds without a sign of life restarts the chip'))
    chain(step('Set the pins, run the processor at 400 MHz, start the random unit. Check the chip\'s settings','n','Red light blinks 4 or 8 times:<br>locks half done, or wrong memory setting'))
    chain(step('Test its own ML-DSA-87 and hash code with known answers, then hash itself','n','Blinks 5 (test) or 7 (loader damaged)'))
    chain(step('Start the 32 MB working memory and test it','n','Blinks 6'))
    chain(step('Copy the program image from the 64 MB flash to the working memory, and its core into the code memory','y'))
    b=step('Check the ML-DSA-87 signature and the hashes, twice, with a random pause between. Check that the version is not too old','g','Try backup A, then backup B.<br>None good: blinks 1, or 2 if too old',60); chain(b)
    chain(step('Make the window read only, lock the loader away, jump to the core'))
    fy=y; y+=40
    chain(step('Set the memory rules: data can\'t run, code can\'t be changed, the outside can\'t be read. Clear and fill the variables'))
    chain(step('Start caches, crystals, keypad, screen, serial port and buses. Make the hardware key'))
    chain(step('Test hashes, AES and the random generator with known answers','n','SELF-TEST FAILED on the screen,<br>every command refused'))
    chain(step('Open the encrypted link to the SE052F. Fetch the store key. Finish a wipe that was cut off','g'))
    chain(step('Open the key store: compare the three copies, repair a bad one, check that the state is the newest','g','KEY STORE FAULT on the screen'))
    chain(step('Start USB. Test ECDSA, ECDH, ML-DSA and ML-KEM. Hash the whole program once more','n','SELF-TEST FAILED, every command refused'))
    chain(step('<b>HSM ready on the screen, green light.</b> From here on: the endless loop','b',None,44)); d.band(0,fy,1000,24,'FIRMWARE: runs in the 192 KB code memory')
    return d
def piece():
    d=Dia('call-a-piece','How one function calls another that is not in the chip'); title(d,1000,'The compiler knows nothing of this. inside.py cuts the finished program and puts a short entry in the core for each call.')
    for i,t in enumerate(('Piece A, work area','Core, always in the chip','Outside, and when it goes wrong')): d.pane(i*333.4,60,333.3,690,t)
    a=d.box(25,104,280,44,'A function calls a function in piece B','y'); d.num(25,104,1)
    e=d.box(358,104,280,62,'Entry for that function: notes who called, so that the way back is known','n'); d.num(358,104,2); d.edge(a,e,st='entryX=0;entryY=0.35;')
    f=d.cell('Is B inside already?','rhombus;fontSize=13;strokeWidth=1.4;fillColor=#ffffff;strokeColor=#555555;',398,190,200,76); d.edge(e,f)
    g=d.box(358,300,280,58,'Interrupts wait. Throw out what is in B\'s place. Open the window for a moment','n'); d.num(358,300,3); d.edge(f,g,'no')
    m=d.box(710,300,262,58,'Working memory: piece B, up to 16 KB, 2 KB on average','y'); d.edge(m,g,'copy')
    h=d.box(358,386,280,58,'Close the window. Make the code memory unchangeable again. <b>Hash the copy</b>','g'); d.num(358,386,4); d.edge(g,h)
    k=d.cell('Hash in the signed table?','rhombus;fontSize=13;strokeWidth=1.4;fillColor=#ffffff;strokeColor=#555555;',378,470,240,80); d.edge(h,k)
    r=d.box(692,481,280,58,'Try again. Wrong three times: the chip restarts and loads from flash','r'); d.edge(k,r,'no','#a32020')
    j=d.box(25,560,280,58,'The function in B runs, at full speed, from its checked place','y'); d.num(25,560,5)
    d.edge(k,j,'yes',st='exitX=0.5;exitY=1;entryX=1;entryY=0.5;',pts=((498,589),)); d.edge(f,j,'yes',st='exitX=0;exitY=0.5;entryX=0.5;entryY=0;',pts=((165,228),))
    l=d.box(358,650,280,76,'Way back: is A still in its place? If B took it, fetch and check A again. Then carry on in A','n'); d.num(358,650,6); d.edge(j,l,st='exitX=0.5;exitY=1;entryX=0;entryY=0.5;')
    d.box(0,768,1000,42,'Constants outside work much the same way: reading one stops in the fault handler, which fetches the 1 KB around it, hashes the copy and answers from there.','p','dashed=1;',12)
    return d
def sign():
    d=Dia('one-signature','One ML-DSA-87 signature, step by step'); L=('You','PC','Main chip: interrupts','Main chip: the loop','SE052F and memories'); w=236; title(d,w*5,'You have logged in already, so the PIN is checked and the storage secret is in the chip. Red: the private key is in the clear there.')
    for i,t in enumerate(L): d.pane(i*w,56,w,774,t,'#fafbfc' if i not in(2,3) else '#f4f6fa')
    def b(l,y,h,t,k='n',n=None):
        r=d.box(l*w+12,y,w-24,h,t,k,fs=12); 
        if n: d.num(l*w+12,y,n)
        return r
    s=[b(1,92,62,'Sends the request: key number and what to sign','b',1),b(2,92,62,'USB handler collects the bytes, puts the whole command in the mailbox (4 KB) and wakes the loop','n',2),
       b(3,172,62,'Takes the command. Is a user logged in, and may this key do this?','n',3),b(4,252,76,'Flash: the key, encrypted. Each sector is compared with its hash','g'),b(3,252,76,'Fetches the key and opens it with the store key and the storage secret. It is now in the clear, in the stack','r',4),
       b(3,346,62,'Shows what it is about to sign. Waits up to 30 seconds','n',5),b(0,346,62,'Reads the screen, presses APPROVE','b',6),b(2,346,62,'Meanwhile: tells the PC every 1.5 s to keep waiting, feeds the watchdog','n'),
       b(3,426,48,'Takes 32 fresh random bytes','n',7),
       b(3,492,92,'<b>Signs.</b> Spreads the key out to its full size, then tries until a signature fits the rules. Each try is matrix, NTT and hash work','r',8),
       b(3,602,62,'<b>Checks the signature</b> with the public key. Wrong: nothing goes out','g',9),b(3,682,48,'Clears key and working values','n',10),
       b(2,748,62,'USB handler sends 4,627 bytes back in parts','n',11),b(1,748,62,'Has the signature. Never saw the key or the PIN','b',12)]
    E=d.edge; E(s[0],s[1]); E(s[1],s[2],st='exitX=0.5;exitY=1;entryX=0;entryY=0.5;'); E(s[3],s[4]); E(s[2],s[4]); E(s[4],s[5]); E(s[5],s[8]); E(s[8],s[9]); E(s[9],s[10]); E(s[10],s[11]); E(s[11],s[12],st='exitX=0.5;exitY=1;entryX=1;entryY=0.5;'); E(s[12],s[13])
    E(s[6],s[5],'press',st='exitX=0.5;exitY=1;entryX=0;entryY=0.85;dashed=0;',pts=((118,420),(w*3-6,420),(w*3-6,399)))
    d.band(0,830,w*5,24,'DONE: the screen shows the result, and the loop sleeps until the next byte, key or 100 ms tick')
    return d
if __name__=='__main__':
    for f in (paths,memory,power,piece,sign): f().save(sys.argv[1])
