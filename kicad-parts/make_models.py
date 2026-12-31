"""Draw the 3D models in hsm-parts.3dshapes from the sizes in parts.json. Needs CadQuery 2.8.
Usage: python3 make_models.py [name ...]     (no names: all of them)

All sizes are nominal and in mm. Axes are KiCad's for 3D models: x right, y up the page, z away from the board, z = 0 on the board."""
import json,math,os,sys
from concurrent.futures import ProcessPoolExecutor
import cadquery as cq
HERE=os.path.dirname(os.path.abspath(__file__)); D=json.load(open(HERE+'/parts.json'))
BLACK=(.09,.09,.10); DARK=(.04,.04,.05); METAL=(.75,.75,.77); GOLD=(.85,.69,.30); BRASS=(.80,.64,.32); GREY=(.55,.55,.55)
WHITE=(.93,.93,.90); BLUE=(.03,.16,.38); GLASS=(.02,.02,.025); LIT=(.12,.20,.24); MILK=(.82,.82,.79); YELLOW=(.95,.80,.12); COIL=(.28,.28,.30)

def box(x0,y0,z0,x1,y1,z1): return cq.Workplane('XY').box(x1-x0,y1-y0,z1-z0,centered=False).translate((x0,y0,z0))
def cbox(w,h,z0,z1,x=0,y=0): return box(x-w/2,y-h/2,z0,x+w/2,y+h/2,z1)
def cyl(d,z0,z1,x=0,y=0): return cq.Workplane('XY').circle(d/2).extrude(z1-z0).translate((x,y,z0))
def join(shapes):
    r=shapes[0]
    for s in shapes[1:]: r=r.union(s)
    return r
def loft(w0,h0,z0,w1,h1,z1,dy=0,r=0):
    a,b=cq.Workplane('XY').rect(w0,h0),None
    s=a.workplane(offset=z1-z0).center(0,dy).rect(w1,h1).loft(combine=True).translate((0,0,z0))
    return s.edges('not(#Z or |X or |Y)').fillet(r) if r else s

def no_lead(p):
    """QFN or WSON. sides 4: pads all round, pin 1 top left, counting down. sides 2: pads left and right."""
    w,h,ht,b,l,t=p['body_x'],p['body_y'],p['height'],p['lead_width'],p['lead_length'],p['lead_thickness']
    e=.01                                             # leads show at the edge, flush with the body
    pads=[]
    n=p['pins']//p['sides']
    for i in range(n):
        c=(i-(n-1)/2)*p['pitch']
        for s in(-1,1): pads.append(cbox(l+e,b,0,t,s*(w/2-l/2+e/2),c))
        if p['sides']==4:
            for s in(-1,1): pads.append(cbox(b,l+e,0,t,c,s*(h/2-l/2+e/2)))
    pads.append(cbox(p['pad_x'],p['pad_y'],0,t)); leads=join(pads)
    body=cbox(w,h,p['standoff'],ht).cut(leads); d=min(w,h)*.09
    dot=cyl(d,ht-.02,ht+.005,-w/2+d*1.6,h/2-d*1.6); return [('body',body.cut(dot),BLACK),('leads',leads,METAL),('pin1',dot,GREY)]

def inductor(p):
    w,h,t,e=p['length'],p['width'],p['height'],p['terminal']; k=.05
    core=cbox(w-2*k,h-2*k,k,t-k)
    ends=join([cbox(e,h,0,t,s*(w/2-e/2)) for s in(-1,1)]).cut(core)
    return [('core',core,COIL),('terminals',ends,METAL)]

def usb_c(p):
    w,l,h,b=p['shell_width'],p['shell_length'],p['shell_height'],p['shell_bottom']; ow,oh=p['opening_width'],p['opening_height']; z=b+h/2
    f=-p['front_from_origin']; bk=f+l                 # the mouth faces -y
    def slot(a,c,y0,y1): return cq.Workplane('XZ',origin=(0,y1,z)).rect(a,c).extrude(y1-y0).edges('|Y').fillet(c/2-.01)
    shell=slot(w,h,f,bk).cut(slot(ow,oh,f-1,bk-p['back_wall']))
    lw,lt=p['leg_length_y'],p['leg_thickness']; legs=[]
    for s in(-1,1):
        for y,ln in((p['front_leg_y'],lw[0]),(p['rear_leg_y'],lw[1])): legs.append(cbox(lt,ln,-p['leg_depth'],z,s*(w/2-lt/2),y))
    shell=shell.union(join(legs).cut(slot(ow,oh,f-1,bk+1)))
    inner=slot(ow-.02,oh-.02,bk-p['back_wall']-1.2,bk-p['back_wall'])
    tongue=cbox(p['tongue_width'],p['tongue_length'],z-p['tongue_thickness']/2,z+p['tongue_thickness']/2,0,bk-p['back_wall']-1.2-p['tongue_length']/2)
    base=cbox(w-2,2.2,.0,b+.3,0,bk-1.3).cut(shell).cut(cbox(w,2,-1,.12,0,bk+.7)); pegs=join([cyl(p['peg_diameter'],-p['peg_depth'],b+.2,s*p['peg_spacing']/2,p['peg_y']) for s in(-1,1)])
    ty=bk-p['back_wall']-1.2; con=[]
    for i in range(12):
        x=(i-5.5)*.5
        for s in(-1,1): con.append(cbox(.25,3.4,z+s*p['tongue_thickness']/2-.02,z+s*p['tongue_thickness']/2+.02,x,ty-2.2))
    pins=[cbox(p['tail_width'],p['tail_out']+.3,0,.12,q*x,bk+(p['tail_out']-.3)/2) for x in p['tails_x'] for q in(-1,1)]
    return [('shell',shell,METAL),('insulator',join([inner,tongue,base,pegs]),DARK),('contacts',join(con+pins),GOLD)]

def tact(p):
    w,c=p['body'],p['corner']; h1,h2=p['base_height'],p['step_height']; e=(p['lead_span']-w)/2+.04   # the foot is flat outside the body only
    base=cbox(w,w,.03,.35).edges('|Z').chamfer(c); cover=cbox(w,w,.35,h1).edges('|Z').chamfer(c).union(cbox(p['step_width'],p['step_width'],h1,h2).edges('|Z').chamfer(p['step_corner']))
    leads=join([cbox(e,p['lead_width'],0,p['lead_thickness'],a*(p['lead_span']-e)/2,b*p['lead_y']) for a in(-1,1) for b in(-1,1)])
    return [('base',base.cut(leads),BLACK),('cover',cover,METAL),('button',cyl(p['button_diameter'],h2,p['height']),BRASS),('leads',leads,METAL)]

def oled(p):
    """Module only. Origin: header pin 1, underside of the module's board. Pins point down."""
    w,h,t=p['board_width'],p['board_height'],p['board_thickness']; x0,y1=-p['pin1_from_left'],p['pins_from_top']; y0=y1-h
    b=box(x0,y0,0,x0+w,y1,t); ix,iy=p['hole_inset']; hx,hy=p['hole_spacing']; H=[(x0+ix+i*hx,y1-iy-j*hy) for i in(0,1) for j in(0,1)]
    for c in H: b=b.cut(cyl(p['hole_diameter'],-1,9,*c))
    nw,nh=p['notch']; b=b.cut(box(x0+(w-nw)/2,y0-1,-1,x0+(w+nw)/2,y0+nh,9))   # room for the glass's flat cable
    P=[i*2.54 for i in range(4)]
    for x in P: b=b.cut(cyl(1,-1,9,x))
    rings=join([cyl(p['hole_pad_diameter'],t,t+.03,*c).cut(cyl(p['hole_diameter'],0,9,*c)) for c in H]+[cyl(1.7,t,t+.35,x) for x in P])
    pins=join([cbox(.64,.64,-p['header_plastic']-p['pin_length'],t+p['pin_front'],x) for x in P]); hdr=box(-1.27,-1.27,-p['header_plastic'],8.89,1.27,0).cut(pins)
    gx=x0+(w-p['glass_width'])/2; gy=y1-p['glass_from_top']; g=box(gx,gy-p['glass_height'],t,gx+p['glass_width'],gy,t+p['glass_thickness'])
    ax=x0+(w-p['active_width'])/2; ay=y1-p['active_from_top']; z=t+p['glass_thickness']; a=box(ax,ay-p['active_height'],z-.02,ax+p['active_width'],ay,z+.005)
    return [('board',b.cut(pins),BLUE),('metal',rings.cut(pins),METAL),('pins',pins,GOLD),('header',hdr,DARK),('glass',g.cut(a),GLASS),('active_area',a,LIT)]

def cell(p): return [('can',cyl(p['diameter'],0,p['height']).edges('>Z').fillet(.4),METAL),('negative',cyl(p['diameter']-2.4,-.005,.01),GREY)]

def mx(p):
    """Origin: centre post, where the switch meets the board."""
    s=p['top_housing']; q=p['lower_housing']; f=p['plate_top']; z=f+p['above_plate']
    low=cbox(q,q,0,f).union(cbox(s,s,f,f+1)); top=loft(s-.6,s-.6,f+1,s*.68,s*.70,z,.4)
    st=p['stem_cross']; a=p['stem_arm']; stem=join([cbox(7,5.4,z-.4,z+.01),cbox(st,a[0],z,z+p['stem_height']),cbox(a[1],st,z,z+p['stem_height'])])
    posts=join([cyl(p['post_diameter'],-p['post_depth'],0)]+[cyl(p['peg_diameter'],-p['post_depth'],0,s_*5.08) for s_ in(-1,1)])
    pins=join([cbox(1.0,.2,-p['pin_depth'],1,x,y) for x,y in((-3.81,2.54),(2.54,5.08))])
    return [('lower',low.union(posts).cut(pins),DARK),('top',top.cut(stem),MILK),('stem',stem,YELLOW),('pins',pins,BRASS)]

def keycap(p):
    """Origin as for the switch, so both take the same position."""
    b,t,h,k=p['base'],p['top'],p['height'],p['wall']; z=p['bottom_above_board']
    out=loft(b[0],b[1],z,t[0],t[1],z+h,p['top_shift']).edges('not(#Z or |X or |Y)').fillet(1.0)
    inn=loft(b[0]-2*k,b[1]-2*k,z-.01,t[0]-2*k,t[1]-2*k,z+h-p['top_thickness'],p['top_shift'])
    post=cyl(5.6,z+1,z+h-p['top_thickness']); cut=cbox(4.1,1.3,z,p['stem_top']).union(cbox(1.17,4.1,z,p['stem_top']))
    return [('cap',out.cut(inn).union(post).cut(cut),WHITE)]

def hotswap(p):
    """Origin: switch centre. Sits under the board: z = 0 is the board's lower face, the body hangs below. Contacts at (-3.81, 2.54) and (2.54, 5.08)."""
    t=p['height']; C=((-3.81,2.54),(2.54,5.08)); (x0,x1),(y0,y1)=p['body_x'],p['body_y']; tw=p['tab_width']
    body=join([box(x0,y0,-t,x1,y0+p['low_part'],0),box(p['step_x'],y0,-t,x1,y1,0)]+[cyl(p['boss_diameter'],-t,p['boss_height'],*q) for q in C]).cut(join([cbox(1.2,.6,-t-1,9,*q) for q in C]))
    ca,cb=C; tabs=join([box(p['tab_x'][0],ca[1]-tw/2,-p['contact_height'],x0,ca[1]+tw/2,0),box(x1,cb[1]-tw/2,-p['contact_height'],p['tab_x'][1],cb[1]+tw/2,0)])
    return [('body',body,BLACK),('tabs',tabs,METAL)]

def led(p,colour):
    """0603 light with a flat clear lens. The outside is the maker's; the end metal and the chip inside are drawn by eye."""
    l,w,h,e,t=p['length'],p['width'],p['height'],p['terminal'],p['substrate']; c={'G':(.10,.85,.30),'R':(.95,.08,.06)}[colour]
    base=cbox(l-2*e+.2,w,.03,t); ends=join([cbox(e,w,0,t+.015,s*(l-e)/2) for s in(-1,1)]).cut(base)
    lens=cbox(l-.5,w,t,h).edges('>Z').chamfer(.03).cut(ends); chip=cbox(.28,.28,h-.001,h+.004)
    return [('substrate',base,WHITE),('terminals',ends,GOLD),('lens',lens.cut(chip),(*c,.45)),('chip',chip,c)]

def build(name):
    p=D[name]; a=cq.Assembly(name=name)
    for n,s,c in globals()[p['shape']](p['mm'],*([p['colour']] if 'colour' in p else [])):
        assert s.val().isValid(),(name,n); a.add(s,name=n,color=cq.Color(*c))
    f=f'{HERE}/hsm-parts.3dshapes/{name}.step'; a.export(f); t=open(f).read()
    import re; t=re.sub(r"(FILE_NAME\('[^']*',')[^']*",r"\g<1>2026-12-31T00:00:00",t); open(f,'w').write(t)   # same file from the same sizes
    b=a.toCompound().BoundingBox(); return name,[round(v,3) for v in(b.xmin,b.xmax,b.ymin,b.ymax,b.zmin,b.zmax)],os.path.getsize(f)//1024
if __name__=='__main__':
    names=sys.argv[1:] or list(D)
    with ProcessPoolExecutor(4) as x:
        for r in x.map(build,names): print(*r,'kB')
