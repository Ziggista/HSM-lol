# Main board with a see-through screen: one picture without the screen, one with it, blended by blend.py
D="-D HSM_PARTS_3D=/r/w/vc/hsm-parts.3dshapes"; Q="--quality high --background opaque $D"
python3 ghost.py; cp m.kicad_pro mn.kicad_pro
A="--perspective --zoom 0.95 --rotate 318,0,18"
kicad-cli pcb render -w 1700 --height 1200 --side top $A $Q -o g-a0.png mn.kicad_pcb >/dev/null &
kicad-cli pcb render -w 1700 --height 1100 --side top --zoom 1.0 $Q -o g-t0.png mn.kicad_pcb >/dev/null &
kicad-cli pcb render -w 1700 --height 1200 --side top $A $Q -o g-a1.png m.kicad_pcb >/dev/null &
kicad-cli pcb render -w 1700 --height 1100 --side top --zoom 1.0 $Q -o g-t1.png m.kicad_pcb >/dev/null & wait
