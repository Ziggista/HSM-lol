python3 p.py; Q="--quality high --background opaque -D HSM_PARTS_3D=/r/w/vb/hsm-parts.3dshapes"
kicad-cli pcb render -w 1500 --height 1650 --side top --zoom 0.9 $Q -o f0.png v.kicad_pcb
kicad-cli pcb render -w 1700 --height 1500 --side top --perspective --zoom 0.75 --rotate 318,0,18 $Q -o f1.png v.kicad_pcb
kicad-cli pcb render -w 1500 --height 1650 --side bottom --zoom 0.9 $Q -o b0.png v.kicad_pcb
kicad-cli pcb render -w 1700 --height 1500 --side bottom --perspective --zoom 0.8 --rotate 318,0,18 $Q -o b1.png v72.kicad_pcb
ls
