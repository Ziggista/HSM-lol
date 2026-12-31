D="-D HSM_PARTS_3D=/r/w/vc/hsm-parts.3dshapes"; Q="--quality high --background opaque $D"
python3 p.py; kicad-cli pcb export vrml --units tenths --user-origin 43.2x106.8mm $D -o m.wrl m.kicad_pcb | tail -1; python3 p.py x
kicad-cli pcb render -w 1700 --height 1100 --side top --zoom 1.0 $Q -o main.png mb.kicad_pcb >/dev/null &
kicad-cli pcb render -w 1700 --height 1200 --side top --perspective --zoom 0.95 --rotate 318,0,18 $Q -o main-screen.png m.kicad_pcb >/dev/null &
kicad-cli pcb render -w 1400 --height 1400 --side top --zoom 0.9 $Q -o keys.png k.kicad_pcb >/dev/null &
kicad-cli pcb render -w 1700 --height 1700 --side top --perspective --zoom 0.62 --rotate 325,0,12 $Q -o box.png ka.kicad_pcb >/dev/null & wait
