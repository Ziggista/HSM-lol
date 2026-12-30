"""Sealed case for the HSM board. Needs: pip install manifold3d trimesh numpy
Usage: python3 make_case.py <output folder> <HSM5.kicad_pcb>
Makes one base and two lids: a plain one, and one with a window and a second button for the optional screen.
Units are mm. Origin is the board's lower-left corner, seen from the top."""
import sys, numpy as np, trimesh
from manifold3d import Manifold as M, CrossSection as C

# --- board (change these when the board changes) ---
BX, BY, BT = 63.8, 38.0, 1.6   # board version 5, same outline as version 4
HOLES = [(2.3, 35.7), (2.3, 2.3), (61.5, 35.7), (61.5, 2.3)]
BUTTON = (3.5, 26.4); BUTTON_H = 1.9
LEDS = [(23.1, 21.0), (23.1, 19.3)]
USB_Y = 26.17; USB_H = 3.26; USB_W = 8.94
USB_PROUD = -0.15         # socket face, measured from the board's outer edge
NOTCH = (62.95, 18.87, 33.47)  # board notch at the socket: x, y from, y to
# optional screen (ER-TFT1.14-2 on 1.5 mm foam) and NEXT button
NEXT = (3.1, 20.1)
PANEL = (5.8, 1.0, 36.8, 18.6); PANEL_Z = (1.5, 3.1)   # above the board; its ribbon bulges 0.5 to the right
VIEW = (7.42, 2.37, 32.33, 17.23)                      # lit area
SHEET = (6.0, 1.2, 34.2, 18.2, 1.0)                    # clear acrylic, glued in from inside: x, y, x, y, thickness
# --- case ---
FLOOR, STAND, HEAD = 3.0, 1.5, 3.6
WALL, END, GAP, ROOF = 2.0, 1.5, 0.3, 2.0
SEAL = (24.0, 8.0, 0.25)  # label recess on both long sides

z_board = FLOOR + STAND; z_top = z_board + BT
z_ceil = z_top + HEAD; H = z_ceil + ROOF
z_seam = z_top + USB_H / 2
x0, x1 = -GAP - WALL, BX + GAP + END
y0, y1 = -GAP - WALL, BY + GAP + WALL

def box(ax, ay, az, bx, by, bz): return M.cube([bx-ax, by-ay, bz-az]).translate([ax, ay, az])
def cyl(x, y, za, zb, d): return M.cylinder(zb-za, d/2, d/2, 48).translate([x, y, za])
def rbox(ax, ay, az, bx, by, bz, r):
    s = C.square([bx-ax-2*r, by-ay-2*r]).translate([ax+r, ay+r]).offset(r, quality=48)
    return M.extrude(s, bz-az).translate([0, 0, az])

outer = rbox(x0, y0, 0, x1, y1, H, 2.5)
usb_z = z_top + USB_H/2
usb = rbox(-USB_W/2-0.25, -USB_H/2-0.25, 0, USB_W/2+0.25, USB_H/2+0.25, 8, 1.6)
plug = rbox(-6.6, -3.4, 0, 6.6, 3.4, 8, 2.6)
turn = lambda m, x: m.rotate([90, 0, 90]).translate([x, USB_Y, usb_z])
usb_cut = turn(usb, BX-1.5) + turn(plug, BX+USB_PROUD)
# collar that fills the notch, so there is no way in around the socket
collar = box(NOTCH[0]+0.2, NOTCH[1]+0.2, FLOOR-0.1, BX+GAP+0.1, NOTCH[2]-0.2, z_ceil+0.1)
seals = M()
for ya, yb in ((y0-1, y0+SEAL[2]), (y1-SEAL[2], y1+1)):
    seals += box(BX/2-SEAL[0]/2, ya, H/2-SEAL[1]/2, BX/2+SEAL[0]/2, yb, H/2+SEAL[1]/2)

# base
base = outer ^ box(x0-1, y0-1, -1, x1+1, y1+1, z_seam)
base -= rbox(-GAP, -GAP, FLOOR, BX+GAP, BY+GAP, H, 1.2)
for h in HOLES: base += cyl(*h, FLOOR-0.1, z_board, 4.4)
for h in HOLES: base -= cyl(*h, -1, H, 2.3) + cyl(*h, -1, 1.8, 4.4)
base += collar ^ box(0, 0, 0, x1, y1, z_seam)
base -= usb_cut + seals

# lid, with a lip that overlaps the base so nothing can be slid through the seam
def make_lid(screen):
    lid = outer ^ box(x0-1, y0-1, z_seam, x1+1, y1+1, H+1)
    lid -= rbox(-GAP, -GAP, 0, BX+GAP, BY+GAP, z_ceil, 1.2)
    lip = rbox(-GAP+0.15, -GAP+0.15, z_top+0.3, BX+GAP-0.15, BY+GAP-0.15, z_ceil+0.1, 1.1) \
        - rbox(0.8, 0.8, 0, BX-0.8, BY-0.8, H, 0.6)
    lip -= box(BX-2, USB_Y-7.6, 0, BX+2, USB_Y+7.6, z_ceil)
    lip -= box(-1, BUTTON[1]-3.8, 0, 2, BUTTON[1]+3.8, z_ceil)
    if screen: lip -= box(-1, NEXT[1]-3.4, 0, 2, NEXT[1]+3.4, z_ceil)
    lid += lip
    for h in HOLES: lid += cyl(*h, z_top, z_ceil+0.1, 4.2)
    for h in HOLES: lid -= cyl(*h, 0, z_top+4.6, 1.7)
    lx = LEDS[0][0]
    lid += box(lx-1.5, (18.75 if screen else LEDS[1][1]-1.3), z_top+1.2, lx+1.5, LEDS[0][1]+1.3, z_ceil+0.1)
    for l in LEDS: lid -= cyl(*l, 0, H-0.6, 1.2)      # 0.6 mm skin glows, no opening
    lid -= cyl(*BUTTON, 0, H+1, 4.6)
    if screen:
        lid -= cyl(*NEXT, 0, H+1, 4.0)
        lid -= box(VIEW[0]-0.3, VIEW[1]-0.3, 0, VIEW[2]+0.3, VIEW[3]+0.3, H+1)
        lid -= box(SHEET[0]-0.2, SHEET[1]-0.2, z_ceil-0.05, SHEET[2]+0.2, SHEET[3]+0.2, z_ceil+SHEET[4]+0.05)
    lid += collar ^ box(0, 0, z_seam, x1, y1, H)
    lid -= usb_cut + seals
    return lid
lid, lid_screen = make_lid(False), make_lid(True)

# approve button: dropped in from inside, its flange stops it falling out
fl = z_top + BUTTON_H
button = cyl(*BUTTON, fl, fl+1.4, 6.4) + cyl(*BUTTON, fl+1.3, H+0.6, 4.0)
next_button = cyl(*NEXT, fl, fl+1.4, 5.2) + cyl(*NEXT, fl+1.3, H+0.6, 3.4)

# stand-in for the fitted board
pcb = rbox(0, 0, z_board, BX, BY, z_top, 1.0)
pcb -= box(NOTCH[0], NOTCH[1], 0, BX+1, NOTCH[2], H)
for h in HOLES: pcb -= cyl(*h, 0, H, 2.2)
pcb += rbox(-USB_W/2, -USB_H/2, 0, USB_W/2, USB_H/2, 7.3, 1.4).rotate([90, 0, 90]).translate([BX+USB_PROUD-7.3, USB_Y, usb_z])
import re
kicad = sys.argv[2] if len(sys.argv) > 2 else None
if kicad:
    from math import radians, cos, sin
    HT = {'U1':1.6,'U6':0.9,'SW1':1.9,'J5':1.0,'Q1':1.25,'SW4':1.9,'U3':1.75,'U4':1.75,'U2':1.45,'U5':1.45,'Y1':0.8,'L1':1.2,'F1':1.2,'SW3':1.9,'D1':0.8,'D2':0.8}
    for m in re.split(r'\n\t\(footprint ', open(kicad).read())[1:]:
        ref = re.search(r'"Reference" "([^"]*)"', m)
        if not ref or ref[1][0] not in 'UYLFSRCDQJ' or ref[1] in ('J1','J2','J3','J4') : continue
        ref = ref[1]; at = [float(v) for v in re.search(r'\n\t\t\(at ([^)]*)\)', m)[1].split()]
        a = radians(at[2]) if len(at) > 2 else 0
        px, py = [], []
        for p in re.finditer(r'\(pad "[^"]*"[\s\S]*?\(at ([-\d.]+) ([-\d.]+)[^)]*\)\s+\(size ([\d.]+) ([\d.]+)\)', m):
            u, v, w, h = map(float, p.groups())
            for su, sv in ((w,h),(-w,-h),(w,-h),(-w,h)):
                X, Y = u+su/2, v+sv/2
                px.append(at[0]+X*cos(a)+Y*sin(a)-35.2); py.append(72.0-(at[1]-X*sin(a)+Y*cos(a)))
        if px: pcb += box(min(px), min(py), z_top, max(px), max(py), z_top+HT.get(ref, 0.9))

panel = box(PANEL[0], PANEL[1], z_top+PANEL_Z[0], PANEL[2]+0.5, PANEL[3], z_top+PANEL_Z[1])
sheet = box(SHEET[0], SHEET[1], z_ceil, SHEET[2], SHEET[3], z_ceil+SHEET[4])
parts = {'base': base, 'lid': lid, 'approve-button': button, 'lid-screen': lid_screen, 'next-button': next_button}
ok = True
def check(allp):
    global ok
    names = list(allp)
    for i, a in enumerate(names):
        for b in names[i+1:]:
            v = (allp[a] ^ allp[b]).volume()
            if v > 0.01: ok = False; print('OVERLAP', a, b, [(round(c.volume(), 3), np.round(c.bounding_box(), 1).tolist()) for c in (allp[a]^allp[b]).decompose()])
check({'base': base, 'lid': lid, 'approve-button': button, 'board': pcb})
check({'base': base, 'lid-screen': lid_screen, 'approve-button': button, 'next-button': next_button, 'board': pcb, 'panel': panel, 'sheet': sheet})
out = sys.argv[1]
for n, m in parts.items():
    g = m.to_mesh(); t = trimesh.Trimesh(g.vert_properties[:, :3], g.tri_verts)
    pieces = len(m.decompose())
    print(n, 'watertight', t.is_watertight, 'pieces', pieces, 'size', np.round(t.extents, 1), 'cm3', round(m.volume()/1000, 1))
    ok &= t.is_watertight and pieces == 1
    if n.startswith('lid'): t.apply_transform(trimesh.transformations.rotation_matrix(np.pi, [1, 0, 0]))
    t.apply_translation([0, 0, -t.bounds[0][2]]); t.export(f'{out}/{n}.stl')
print('PASS' if ok else 'FAIL')
