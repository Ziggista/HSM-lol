"""Write hsm-parts.pretty and hsm-parts.kicad_sym from the sizes in parts.json. Plain Python, no KiCad needed.
Footprint axes: x right, y down. Usage: python3 make_footprints.py"""
import json,os,uuid
H=os.path.dirname(os.path.abspath(__file__)); D=json.load(open(H+'/parts.json')); N=0
def u():
    global N; N+=1; return str(uuid.uuid5(uuid.NAMESPACE_URL,f'hsm-parts-{N}'))
def prop(k,v,x,y,layer,hide=False,s=1): return f'\t(property "{k}" "{v}"\n\t\t(at {x:g} {y:g} 0)\n\t\t(layer "{layer}")\n'+('\t\t(hide yes)\n' if hide else '')+f'\t\t(uuid "{u()}")\n\t\t(effects (font (size {s} {s}) (thickness {s*.15:g})))\n\t)\n'
def line(a,b,layer,w): return f'\t(fp_line (start {a[0]:g} {a[1]:g}) (end {b[0]:g} {b[1]:g}) (stroke (width {w}) (type solid)) (layer "{layer}") (uuid "{u()}"))\n'
def rect(x0,y0,x1,y1,layer,w): return f'\t(fp_rect (start {x0:g} {y0:g}) (end {x1:g} {y1:g}) (stroke (width {w}) (type solid)) (fill no) (layer "{layer}") (uuid "{u()}"))\n'
def circ(x,y,d,layer,w): return f'\t(fp_circle (center {x:g} {y:g}) (end {x+d/2:g} {y:g}) (stroke (width {w}) (type solid)) (fill no) (layer "{layer}") (uuid "{u()}"))\n'
def text(t,x,y,layer,s=.8): return f'\t(fp_text user "{t}" (at {x:g} {y:g} 0) (layer "{layer}") (uuid "{u()}") (effects (font (size {s} {s}) (thickness {s*.15:g}))))\n'
def smd(n,x,y,w,h): return f'\t(pad "{n}" smd roundrect (at {x:g} {y:g}) (size {w:g} {h:g}) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.15) (uuid "{u()}"))\n'
def slot(n,x,y,w,h,dw,dh): return f'\t(pad "{n}" thru_hole oval (at {x:g} {y:g}) (size {w:g} {h:g}) (drill oval {dw:g} {dh:g}) (layers "*.Cu" "*.Mask" "F.Paste") (remove_unused_layers no) (uuid "{u()}"))\n'
def hole(x,y,d): return f'\t(pad "" np_thru_hole circle (at {x:g} {y:g}) (size {d:g} {d:g}) (drill {d:g}) (layers "*.Cu" "*.Mask") (uuid "{u()}"))\n'
def tht(n,x,y,d,dr): return f'\t(pad "{n}" thru_hole {"rect" if n=="1" else "circle"} (at {x:g} {y:g}) (size {d:g} {d:g}) (drill {dr:g}) (layers "*.Cu" "*.Mask") (remove_unused_layers no) (uuid "{u()}"))\n'
def model(p,off=(0,0,0),rot=(0,0,0)): return f'\t(model "{p}"\n\t\t(offset (xyz {off[0]:g} {off[1]:g} {off[2]:g}))\n\t\t(scale (xyz 1 1 1))\n\t\t(rotate (xyz {rot[0]:g} {rot[1]:g} {rot[2]:g}))\n\t)\n'
def save(name,descr,tags,attr,body,ry,vy):
    t=f'(footprint "{name}"\n\t(version 20241229)\n\t(generator "hsm-parts")\n\t(generator_version "9.0")\n\t(layer "F.Cu")\n\t(descr "{descr}")\n\t(tags "{tags}")\n'
    t+=prop('Reference','REF**',0,ry,'F.SilkS')+prop('Value',name,0,vy,'F.Fab')+prop('Datasheet','',0,0,'F.Fab',True)+prop('Description','',0,0,'F.Fab',True)
    open(f'{H}/hsm-parts.pretty/{name}.kicad_mod','w').write(t+f'\t(attr {attr})\n'+body+'\t(embedded_fonts no)\n)\n')

def usb():
    f=D['USB_C_HRO_TYPE-C-31-M-12']['land']; o=f['peg_line_y']; b=''
    for n,x in f['pads'].items():
        w=.6 if n in('A1','A4','A9','A12','B1','B4','B9','B12') else .3; b+=smd(n,x,o-f['pad_from']-f['pad_length']/2,w,f['pad_length'])
    for s in(-1,1):
        b+=hole(s*f['peg_x'],o,f['peg_hole'])
        for y,l in((f['rear_slot_y'],f['rear_slot'][1]),(f['front_slot_y'],f['front_slot'][1])): b+=slot('S1',s*f['slot_x'],y,.6+2*f['ring'],l+2*f['ring'],.6,l)
    w=8.94/2; y0,y1=-3.67,3.68; e=o+f['edge_from_peg_line']
    b+=rect(-w,y0,w,y1,'F.Fab',.1)+line((-w,e),(w,e),'Dwgs.User',.1)+text('board edge',0,e-.7,'Dwgs.User',.6)
    for s in(-1,1): b+=line((s*(w+.12),f['rear_slot_y']+1.35),(s*(w+.12),f['front_slot_y']-1.2),'F.SilkS',.12)
    b+=rect(-5.35,-4.75,5.35,4.2,'F.CrtYd',.05)+model('${HSM_PARTS_3D}/USB_C_HRO_TYPE-C-31-M-12.step')
    save('USB_C_HRO_TYPE-C-31-M-12',f['source'],'USB C receptacle USB2.0 16P','smd',b,-5.7,5.2)

def oled():
    m=D['OLED_1.3in_SH1106_I2C_35.4x33.5mm']['mm']; x0=-m['pin1_from_left']; y0=-m['pins_from_top']; W,Hh=m['board_width'],m['board_height']; x1,y1=x0+W,y0+Hh; b=''
    for i in range(4): b+=tht(str(i+1),i*2.54,0,1.7,1.0)
    b+=rect(x0,y0,x1,y1,'F.Fab',.1)+rect(x0-.11,y0-.11,x1+.11,y1+.11,'F.SilkS',.12)+rect(x0-.5,y0-.5,x1+.5,y1+.5,'F.CrtYd',.05)
    gx=x0+(W-m['glass_width'])/2; gy=y0+m['glass_from_top']; b+=rect(gx,gy,gx+m['glass_width'],gy+m['glass_height'],'F.Fab',.1)
    ax=x0+(W-m['active_width'])/2; ay=y0+m['active_from_top']; b+=rect(ax,ay,ax+m['active_width'],ay+m['active_height'],'F.Fab',.1)+text('lit area',ax+m['active_width']/2,ay+m['active_height']/2,'F.Fab')
    ix,iy=m['hole_inset']; hx,hy=m['hole_spacing']
    for i in(0,1):
        for j in(0,1): b+=circ(x0+ix+i*hx,y0+iy+j*hy,m['hole_diameter'],'F.Fab',.1)
    b+=model('${KICAD9_3DMODEL_DIR}/Connector_PinSocket_2.54mm.3dshapes/PinSocket_1x04_P2.54mm_Vertical.step',(0,0,0),(0,0,-90))+model('${HSM_PARTS_3D}/OLED_1.3in_SH1106_I2C_35.4x33.5mm.step',(0,0,8.5+m['header_plastic']))
    save('OLED_1.3in_SH1106_I2C_Socket','1.3 inch 128x64 SH1106 I2C OLED module, 35.4 x 33.5 mm, plugged into a 1x4 2.54 mm socket 8.5 mm tall. Outline from EastRising ER-OLEDM013-1-I2C. Other sellers differ: check yours. The mounting holes are only drawn, not drilled','OLED SH1106 1.3 inch 128x64 I2C','through_hole',b,3.81,-3.4)

def symbol():
    def one(n,p,val):
        t=f'\t(symbol "{n}"\n\t\t(pin_names (offset 1.016))\n\t\t(exclude_from_sim no)\n\t\t(in_bom yes)\n\t\t(on_board yes)\n'
        for k,v,y,h in(('Reference','DS',8.89,0),('Value',n,6.35,0),('Footprint','hsm-parts:OLED_1.3in_SH1106_I2C_Socket',-10.16,1),('Datasheet','~',-12.7,1),('Description',val,-15.24,1)):
            t+=f'\t\t(property "{k}" "{v}"\n\t\t\t(at 0 {y} 0)\n\t\t\t(effects (font (size 1.27 1.27)){" (hide yes)" if h else ""})\n\t\t)\n'
        t+=f'\t\t(symbol "{n}_1_1"\n\t\t\t(rectangle (start -7.62 5.08) (end 12.7 -7.62) (stroke (width 0.254) (type default)) (fill (type background)))\n'
        t+='\t\t\t(text "128 x 64 OLED" (at 6.35 -1.27 900) (effects (font (size 1.27 1.27))))\n'
        for i,(nm,ty) in enumerate(p): t+=f'\t\t\t(pin {ty} line (at -10.16 {2.54-2.54*i:g} 0) (length 2.54) (name "{nm}" (effects (font (size 1.27 1.27)))) (number "{i+1}" (effects (font (size 1.27 1.27)))))\n'
        return t+'\t\t)\n\t)\n'
    G,V=('GND','power_in'),('VCC','power_in'); S=[('SCL','input'),('SDA','bidirectional')]; q='1.3 inch 128x64 SH1106 I2C OLED module, pins from pin 1: '
    open(H+'/hsm-parts.kicad_sym','w').write('(kicad_symbol_lib\n\t(version 20241209)\n\t(generator "hsm-parts")\n\t(generator_version "9.0")\n'+one('OLED_SH1106_I2C_GND_first',[G,V]+S,q+'GND VCC SCL SDA')+one('OLED_SH1106_I2C_VCC_first',[V,G]+S,q+'VCC GND SCL SDA')+')\n')
if __name__=='__main__': usb(); oled(); symbol()
