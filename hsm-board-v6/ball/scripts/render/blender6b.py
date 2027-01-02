"""Pictures of the family 6 ball board in Blender (Cycles), made like rev C's.
Needs `pip install bpy`, export6b.sh's files and colour.json from colour6b.py, all in the folder W.
Usage: python blender6b.py W view [samples] [scale%], or blender -b -P blender6b.py -- W view ...  Set FONTS to the DejaVu folder if it isn't the Linux one.
    views: main back angle screen c-main c-power c-w72 c-usb"""
import bpy,json,math,sys,re,os
from mathutils import Vector,Matrix
if '--' in sys.argv: sys.argv=sys.argv[sys.argv.index('--'):]
FONTS=os.environ.get('FONTS','/usr/share/fonts/truetype/dejavu')
W=sys.argv[1].rstrip('/')+'/'; COL=json.load(open(W+'colour.json')); MOD=json.load(open(W+'models.json')); mm=.001; T0=1.6     # the export's zero is the bottom of the board
D=bpy.data
def mat(name,rgb,metal=0,rough=.5,alpha=1,emit=0,coat=0,trans=0,ior=1.5):
    m=D.materials.get(name)
    if m: return m
    m=D.materials.new(name); m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF'].inputs
    b['Base Color'].default_value=(*rgb,1); b['Metallic'].default_value=metal; b['Roughness'].default_value=rough; b['Alpha'].default_value=alpha
    b['Coat Weight'].default_value=coat; b['Transmission Weight'].default_value=trans; b['IOR'].default_value=ior
    if emit: b['Emission Color'].default_value=(*rgb,1); b['Emission Strength'].default_value=emit
    return m
TIN=lambda: mat('tin',(.72,.71,.69),1,.28); GOLD=lambda: mat('gold',(.86,.60,.25),1,.25); PLASTIC=lambda: mat('plastic',(.018,.018,.02),0,.55)
def generic(c,model):
    r,g,b=c
    if model.startswith('LED_D3') and r>.3: return mat('led3',(.75,.012,.01),0,.15,1,.15,.5)
    if 'Keystone' in model: return mat('steel',(.62,.61,.60),1,.3)
    if model.startswith('C_') and r<.2: return mat('ceramic',(.36,.22,.12),0,.45)
    if 'Crystal_SMD_3225' in model and r<.05: return mat('ceramicdark',(.05,.05,.055),0,.4)
    if abs(r-.709)<.02: return GOLD()
    if abs(r-.645)<.02: return mat('steel',(.62,.61,.60),1,.3) if 'Crystal' in model else TIN()
    if abs(r-.435)<.02: return mat('mark',(.30,.30,.30),0,.7)
    if abs(r-.778)<.02: return mat('white',(.80,.79,.75),0,.5)
    if r<.03: return mat('resistor',(.012,.012,.014),0,.35) if model.startswith(('R_','Fuse')) else PLASTIC()
    return mat('g%.3f%.3f%.3f'%c,c,0,.5)
def library(o,ref,models):
    """Colours of this project's own models, by part name."""
    n=o.name.split(' ')[0].split('.')[0]; m=' '.join(models)
    old=o.data.materials[0]; c=tuple(old.node_tree.nodes['Principled BSDF'].inputs['Base Color'].default_value)[:3] if old and old.use_nodes else (.5,.5,.5)
    r,g,b=c
    if 'Keystone' in m and abs(r-.221)<.02: return mat('steel',(.62,.61,.60),1,.3)
    if 'Hirose_FH12' in m: return mat('steel',(.62,.61,.60),1,.3) if .55<r<.72 and b>.5 else mat('flap',(.10,.055,.03),0,.45) if r-b>.1 and r<.5 else PLASTIC() if r<.05 else mat('white',(.80,.79,.75),0,.5)
    if 'LED_KT' in m:
        col=(.02,.85,.16) if 'G.step' in m else (.95,.03,.02)
        if n=='lens': return mat('lens'+m[-6],tuple(.12+.88*v for v in col),0,.12,.62)
        if max(c)-min(c)>.4 and not(.6<r<.8 and .3<g<.6): return mat('chip'+m[-6],col,0,.4,1,2.2)
    if 'cap' == n: return mat('keycap',(.78,.77,.72),0,.42)
    if r>.8 and g>.5 and b<.1: return mat('stem',(.85,.55,.02),0,.35)
    if abs(r-.523)<.03: return TIN()
    if .55<r<.72 and .35<g<.5 and b<.12: return GOLD()
    if abs(r-.848)<.03: return mat('white',(.80,.79,.75),0,.5)
    if abs(r-.638)<.03: return mat('milk',(.66,.65,.60),0,.3,1,0,0,.25)
    if n=='active_area': return mat('oled',(.004,.007,.012),0,.05)
    if 'OLED' in m and r<.01 and b<.006 and n!='board': return mat('oglass',(.004,.004,.005),0,.05,1,0,1)
    if 'OLED' in m and b>.08 and r<.01: return mat('blue',(.004,.035,.17),0,.3,1,0,.4)
    if abs(r-.263)<.02: return mat('mark',(.30,.30,.30),0,.7)
    if abs(r-.064)<.02: return mat('coil',(.06,.06,.065),0,.6)
    return PLASTIC()
def dedupe(o):
    # pads that KiCad draws twice in one place (the paired USB-C contacts) shade black: keep one
    import bmesh
    b=bmesh.new(); b.from_mesh(o.data); seen=set(); kill=[]
    for f in b.faces:
        k=tuple(sorted(tuple(round(c*1e6) for c in v.co) for v in f.verts))
        if k in seen: kill.append(f)
        seen.add(k)
    if kill: bmesh.ops.delete(b,geom=kill,context='FACES'); b.to_mesh(o.data); print('removed',len(kill),'doubled faces')
    b.free()
def load(n):
    before=set(D.objects); bpy.ops.import_scene.gltf(filepath=W+n+'.glb'); O=[o for o in D.objects if o not in before]; cop=[]
    for o in [o for o in O if o.type=='MESH']:
        root=o
        while root.parent and not re.match(r'^[A-Z]+\d+(\.\d+)?$',root.name.split(' ')[0]) : root=root.parent
        ref=next((k for k in [w.split('.')[0] for w in o.name.split(' ')]+[root.name.split(' ')[0].split('.')[0]] if k in MOD[n]),None)
        if ref is None:
            ms=o.data.materials[0].name.split('.')[0] if o.data.materials else ''; b=D.materials[o.data.materials[0].name].node_tree.nodes['Principled BSDF'].inputs; c=b['Base Color'].default_value[:]; z=sum((o.matrix_world@Vector(v)).z for v in o.bound_box)/8
            zs=[(o.matrix_world@Vector(v)).z for v in o.bound_box]; k=max(zs)-min(zs)
            if k<.0001 or 1: dedupe(o)
            if c[0]>.95: o.data.materials[0]=mat('silk',(.86,.86,.84),0,.6)
            elif c[2]<.01: o.data.materials[0]=GOLD() if n!='g_keys' else TIN()
            elif abs(c[0]-.5)<.01: o.data.materials[0]=mat('trace',(.72,.36,.16),1,.35)
            elif abs(c[0]-.08)<.01: o.data.materials[0]=mat('mask',(.003,.060,.024),0,.25,.80,0,.35); o['mask']=1
            else: o.data.materials[0]=mat('fr4',(.30,.27,.13),0,.75)
            continue
        ml=MOD[n][ref]['models']; o['ref']=ref
        if o.data.materials and o.data.materials[0]: 
            m=library(o,ref,ml)
            for i in range(len(o.data.materials)): o.data.materials[i]=m if len(o.data.materials)==1 else o.data.materials[i]
            continue
        gen=[x for x in ml if x in COL]
        if not gen: print('no colour for',ref,ml); o.data.materials.append(PLASTIC()); continue
        me=D.meshes.new(ref); V=[];F=[];MI=[]
        for i,p in enumerate(COL[gen[0]]):
            k=len(V); V+=[tuple(c*mm for c in v) for v in p['v']]; F+=[tuple(k+j for j in f) for f in p['f']]; MI+=[i]*len(p['f']); me.materials.append(generic(tuple(p['c']),gen[0]))
        a=o.dimensions[:]; me.from_pydata(V,[],F); me.polygons.foreach_set('material_index',MI); me.shade_smooth(); me.set_sharp_from_angle(angle=.6); o.data=me; bpy.context.view_layer.update()
        if max(abs(x-y) for x,y in zip(a,o.dimensions))>2e-4: print('SIZE CHANGED',ref,[round(x*1000,2) for x in a],[round(x*1000,2) for x in o.dimensions])
    bpy.context.view_layer.update(); return O
FONT={}
def font(p):
    if p not in FONT: FONT[p]=D.fonts.load(p)
    return FONT[p]
def text(s,x,y,z,size,rot=0,m=None,f=FONTS+'/DejaVuSans.ttf',width=None):
    c=D.curves.new('t','FONT'); c.body=s; c.size=size*mm; c.align_x='CENTER'; c.align_y='CENTER'; c.extrude=.00001; c.font=font(f); c.space_line=.9
    o=D.objects.new('text',c); bpy.context.collection.objects.link(o); o.data.materials.append(m or mat('laser',(.42,.42,.41),0,.7)); bpy.context.view_layer.update()
    if width and o.dimensions.x>width*mm: c.size*=width*mm/o.dimensions.x
    o.location=(x*mm,-y*mm,z*mm); o.rotation_euler=(0,0,math.radians(rot)); return o
# what is printed on the bigger chips: part numbers from the parts list, lettering is a guess at the style
MARK={'U1':('STM32H7S3\nL8H6H',1.5,1.15,10.5),'U13':('APS256XXN\nOB9',.9,1.2,5),'U3':('95P32\nIXMN',.8,1.77,3.2),'U4':('95P32\nIXMN',.8,1.77,3.2),'U6':('SE052F2',.62,.87,3.2),'U7':('Winbond\n25Q512JVEQ',.85,.78,6),'U8':('CH340C',1.3,1.77,7),'U10':('MCXW727\nAMFTBT',1.0,.87,5.6),'U12':('TCA9555',.95,1.0,6)}
def marks(n):
    out=[]
    block(n,'U1',13,13,.3,1.1); block(n,'U13',6,8,.3,1.15)
    for r in('L1','L2'): coil(n,r)
    for r,(s,h,z,w) in MARK.items():
        p=MOD[n][r]; a=p['a']; 
        if r in('U3','U4','U8','U12'): a+=90
        a=(a+180)%360-180; a=a-180 if a>90.1 else a+180 if a<-90.1 else a
        out.append(text(s,p['x'],p['y'],z+T0,h,a,width=w))
    return out
def block(n,r,w,h,z0,z1):
    """KiCad has no model of the two ball-grid chips, so they are plain blocks of the right outline over their balls."""
    p=MOD[n][r]; bpy.ops.mesh.primitive_cube_add(size=1,location=(p['x']*mm,-p['y']*mm,(T0+(z0+z1)/2)*mm)); o=bpy.context.object; o.scale=(w*mm,h*mm,(z1-z0)*mm); o.rotation_euler=(0,0,math.radians(p['a'])); bpy.ops.object.transform_apply(location=False,rotation=False)
    v=o.modifiers.new('b','BEVEL'); v.width=.00008; v.segments=2; o.data.materials.append(PLASTIC())
    a=math.radians(p['a']); dx,dy=-w/2+1,h/2-1; x,y=dx*math.cos(a)-dy*math.sin(a),dx*math.sin(a)+dy*math.cos(a)
    bpy.ops.mesh.primitive_cylinder_add(radius=.35*mm,depth=.02*mm,location=((p['x']+x)*mm,(-p['y']+y)*mm,(T0+z1+.005)*mm)); bpy.context.object.data.materials.append(mat('mark',(.30,.30,.30),0,.7))
def coil(n,r):
    """KiCad's model of the two power coils (Sunlord SWPA3015S, 3 x 3 x 1.5 mm) comes out empty, so they are plain blocks of that size."""
    p=MOD[n][r]; bpy.ops.mesh.primitive_cube_add(size=1,location=(p['x']*mm,-p['y']*mm,(T0+.77)*mm)); o=bpy.context.object; o.scale=(3*mm,3*mm,1.5*mm); bpy.ops.object.transform_apply(location=False,rotation=False)
    v=o.modifiers.new('b','BEVEL'); v.width=.0003; v.segments=3; o.data.materials.append(mat('coil',(.06,.06,.065),0,.6))
# as the firmware showed it on the emulated board
def screen(n,dz=0):
    a=[o for o in D.objects if o.name.startswith('active_area')][-1]; P=[a.matrix_world@Vector(v) for v in a.bound_box]; c=sum(P,Vector())/8; z=max(p.z for p in P)/mm+.03
    f=FONTS+'/DejaVuSansMono-Bold.ttf'; g=mat('pix',(.55,.85,1),0,.5,1,3)
    text('MAKE ROOT CA?\nLab root\nK1 to 2036-12-29\nEC121C03539E9442',c.x/mm,-c.y/mm,z,2.9,0,g,f,27)
def world(bg=(.80,.82,.85),floor=None,size=.1):
    s=bpy.context.scene; w=D.worlds.new('w'); s.world=w; w.use_nodes=True; w.node_tree.nodes['Background'].inputs[0].default_value=(.75,.8,.9,1); w.node_tree.nodes['Background'].inputs[1].default_value=.35
    def area(loc,to,p,sz,c=(1,1,1)):
        l=D.lights.new('a','AREA'); l.energy=p; l.size=sz; l.color=c; o=D.objects.new('a',l); s.collection.objects.link(o); o.location=loc; o.rotation_euler=(Vector(to)-Vector(loc)).to_track_quat('-Z','Y').to_euler()
    cx,cy=CENTRE
    area((cx-.16,cy+.14,.22),(cx,cy,0),2.3,.12,(1,.97,.92)); area((cx+.22,cy+.02,.16),(cx,cy,0),1.0,.2,(.9,.95,1)); area((cx,cy-.25,.2),(cx,cy,0),.8,.25)
    if floor is not None:
        bpy.ops.mesh.primitive_plane_add(size=6,location=(cx,cy,floor*mm)); bpy.context.object.data.materials.append(mat('floor',bg,0,.6))
def shot(out,cam,at,lens=70,res=(2400,1700),ortho=None,samples=160,up='Y',fstop=None):
    s=bpy.context.scene; c=D.cameras.new('c'); o=D.objects.new('c',c); s.collection.objects.link(o); s.camera=o; o.location=[v*mm for v in cam]; at=Vector([v*mm for v in at])
    o.rotation_euler=(at-o.location).to_track_quat('-Z',up).to_euler(); c.lens=lens; c.clip_start=.001; c.clip_end=10
    if ortho: c.type='ORTHO'; c.ortho_scale=ortho*mm
    if fstop: c.dof.use_dof=True; c.dof.focus_distance=(at-o.location).length; c.dof.aperture_fstop=fstop
    s.render.engine='CYCLES'; s.cycles.device='CPU'; s.cycles.samples=samples; s.cycles.use_denoising=True; s.cycles.use_adaptive_sampling=True; s.cycles.adaptive_threshold=.05; s.cycles.adaptive_min_samples=12; s.cycles.denoiser='OPENIMAGEDENOISE'; s.cycles.transparent_max_bounces=16; s.cycles.max_bounces=8
    s.render.resolution_x,s.render.resolution_y=res; s.render.resolution_percentage=PCT; s.view_settings.view_transform='AgX'; s.view_settings.look='AgX - Medium High Contrast'; s.view_settings.exposure=EXP
    s.render.image_settings.file_format='PNG'; s.render.filepath=W+'b-'+out+'.png'; bpy.ops.render.render(write_still=True); print('done',out)
V=sys.argv[2]; SAMP=int(sys.argv[3]) if len(sys.argv)>3 else 160; PCT=int(sys.argv[4]) if len(sys.argv)>4 else 100; EXP=-0.45
bpy.ops.wm.read_factory_settings(use_empty=True)
CENTRE=(.085,-.0875); C=(85,-87.5); n='g_screen' if V=='screen' else 'g_main'; load(n); marks(n)
if V=='screen': screen(n)
if V=='back':
    world(floor=None); s=bpy.context.scene
    for l in [o for o in s.objects if o.type=='LIGHT']: l.location.z*=-1; l.rotation_euler=(Vector((*CENTRE,0))-l.location).to_track_quat('-Z','Y').to_euler()
    bpy.ops.mesh.primitive_plane_add(size=6,location=(*CENTRE,.0165)); bpy.context.object.data.materials.append(mat('floor',(.80,.82,.85),0,.6))
    shot(V,(*C,-300),(*C,0),ortho=97,res=(2600,1700),samples=SAMP)
else:
    world(floor=-3.2)
    if V=='main': shot(V,(*C,300),(*C,0),ortho=97,res=(2600,1700),samples=SAMP)
    if V in('angle','screen'): shot(V,(C[0]-62,C[1]-155,155),(C[0]-1,C[1]+1,2),lens=74,res=(2600,1800),samples=SAMP)
    close={'c-main':(101,83,1.35),'c-power':(114,78,1.1),'c-w72':(96,102,1.0),'c-usb':(122,77,1.1)}
    if V in close:
        x,y,k=close[V]; y=-y; shot(V,(x-14*k,y-34*k,36*k),(x,y,0),lens=62,res=(2200,1500),samples=SAMP)
