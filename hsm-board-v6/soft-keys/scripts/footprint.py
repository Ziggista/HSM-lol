"""Writes two footprints into the folder given. The switch is drawn from XKB's drawing TS-1103ST-B-B, rev A1: body 12 x 12, legs 15.2 over all, 5.0 apart, maker's pads 13.0 inside and 16.0 outside.
The pads here are 12.8 inside and 16.6 outside, for a little more solder at each end. 1 and 1 are joined inside the switch, and so are 2 and 2."""
import sys
L=lambda a,b,c,d,l,w:f'\t(fp_line (start {a} {b}) (end {c} {d}) (stroke (width {w}) (type solid)) (layer "{l}"))\n'
box=lambda s,t,l,w:L(-s,-t,s,-t,l,w)+L(s,-t,s,t,l,w)+L(s,t,-s,t,l,w)+L(-s,t,-s,-t,l,w)
o='(footprint "XKB_TS-1103ST"\n\t(version 20241229)\n\t(generator "footprint.py")\n\t(layer "F.Cu")\n\t(descr "XKB TS-1103ST tact switch, 12 x 12 mm, surface mount, 3.8 mm square stem, no locating pins")\n\t(tags "tact switch 12x12 SMD")\n'
for n,y,l in(('Reference',-7.5,'F.SilkS'),('Value',7.5,'F.Fab')): o+=f'\t(property "{n}" "{"REF**" if n=="Reference" else "XKB_TS-1103ST"}" (at 0 {y} 0) (layer "{l}") (effects (font (size 1 1) (thickness 0.15))))\n'
o+='\t(attr smd)\n'+box(6,6,'F.Fab',.1)+''.join(L(sx*6.12,a,sx*6.12,b,'F.SilkS',.12) for sx in(-1,1) for a,b in((-6.12,-3.5),(-1.5,1.5),(3.5,6.12)))+''.join(L(-6.12,y,6.12,y,'F.SilkS',.12) for y in(-6.12,6.12))
c=[(-6.25,-6.25),(6.25,-6.25),(6.25,-3.45),(8.5,-3.45),(8.5,3.45),(6.25,3.45),(6.25,6.25),(-6.25,6.25),(-6.25,3.45),(-8.5,3.45),(-8.5,-3.45),(-6.25,-3.45)]
o+='\t(fp_poly (pts '+' '.join(f'(xy {x} {y})' for x,y in c)+') (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))\n'
for n,y in((1,-2.5),(2,2.5)):
    for x in(-7.35,7.35): o+=f'\t(pad "{n}" smd roundrect (at {x} {y}) (size 1.9 1.4) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.15))\n'
open(sys.argv[1]+'/XKB_TS-1103ST.kicad_mod','w').write(o+')\n')
h='(footprint "Hole_M2.5"\n\t(version 20241229)\n\t(generator "footprint.py")\n\t(layer "F.Cu")\n\t(descr "2.7 mm hole for M2.5, with room for a 5 mm round screw head")\n'
for n,y,l in(('Reference',-3.5,'F.SilkS'),('Value',3.5,'F.Fab')): h+=f'\t(property "{n}" "{"REF**" if n=="Reference" else "Hole_M2.5"}" (at 0 {y} 0) (layer "{l}") (effects (font (size 1 1) (thickness 0.15))))\n'
h+='\t(attr exclude_from_pos_files exclude_from_bom)\n\t(fp_circle (center 0 0) (end 2.5 0) (stroke (width 0.1) (type solid)) (fill no) (layer "F.Fab"))\n\t(fp_circle (center 0 0) (end 2.6 0) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))\n\t(pad "" np_thru_hole circle (at 0 0) (size 2.7 2.7) (drill 2.7) (layers "*.Cu" "*.Mask"))\n)\n'
open(sys.argv[1]+'/Hole_M2.5.kicad_mod','w').write(h)
