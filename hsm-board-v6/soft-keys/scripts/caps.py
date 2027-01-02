"""Printable caps for the soft-click key board, and simple 3D shapes of the switch for the picture. Needs: pip install cadquery
  python caps.py <output folder>
Sizes from XKB's drawing: body 12 x 12 x 3.5 mm, cover up to 4.3 mm, rivets up to 4.0 mm, stem 3.8 mm square with its top at 7.3 +-0.3 mm and 0.3 mm of travel."""
import sys,os,cadquery as cq

SIDE=13.0; FIT=3.95; DEEP=2.0; SKIRT=5.2; STEM=7.3
def cap(text,top=9.3,fit=FIT,side=SIDE):
    """Height zero is the circuit board. The stem's top meets the bottom of the square hole, so the cap stays clear of the switch when pressed, even with the lowest stem and the longest travel."""
    c=cq.Workplane('XY').workplane(offset=SKIRT).rect(side,side).extrude(top-SKIRT).edges('|Z').fillet(1.5).faces('>Z').edges().chamfer(.5)
    c=c.cut(cq.Workplane('XY').workplane(offset=STEM-DEEP-1).rect(fit,fit).extrude(DEEP+1))
    size={1:7.5,2:5.0,4:3.3,5:2.9,7:2.2}[len(text)]
    return c.cut(cq.Workplane('XY').workplane(offset=top-.5).text(text,size,1,kind='bold',halign='center',valign='center'))
KEYS='0 1 2 3 4 5 6 7 8 9 A B C D E F UP DOWN BACK ENTER'.split(); APPROVE=8.5   # APPROVE sits 0.8 mm lower than its neighbours, so a bump finds them first
def switch():
    b=cq.Workplane('XY').box(12,12,3.5,centered=(1,1,0)).union(cq.Workplane('XY').circle(3.5).extrude(4.3)).union(cq.Workplane('XY').rect(3.8,3.8).extrude(STEM))
    l=cq.Workplane('XY')
    for x in(-6.8,6.8):
        for y in(-2.5,2.5): l=l.union(cq.Workplane('XY').center(x,y).box(1.6,1,.3,centered=(1,1,0)))
    return b,l
if __name__=='__main__':
    out=sys.argv[1]; os.makedirs(out,exist_ok=True)
    flip=lambda s,t:s.translate((0,0,-t)).rotate((0,0,0),(1,0,0),180)   # top face down on the printer
    plate=None
    for i,k in enumerate(KEYS):
        p=flip(cap(k),9.3).translate((16*(i%5),16*(i//5),0)); plate=p if plate is None else plate.add(p)
    cq.exporters.export(plate,out+'/caps-20.stl',tolerance=.02,angularTolerance=.2); cq.exporters.export(flip(cap('APPROVE',APPROVE),APPROVE),out+'/cap-approve.stl',tolerance=.02,angularTolerance=.2)
    t=None   # three loose samples to find the right hole size
    for i,f in enumerate((3.85,3.95,4.05)):
        p=flip(cap('ABC'[i],9.3,f),9.3).translate((16*i,0,0)); t=p if t is None else t.add(p)
    cq.exporters.export(t,out+'/fit-test.stl',tolerance=.02,angularTolerance=.2)
