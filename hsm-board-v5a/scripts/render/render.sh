Q="--quality high --background opaque"
kicad-cli pcb render -w 1800 --height 1500 --side top --zoom 1.0 $Q -o t0.png MAIN.kicad_pcb
kicad-cli pcb render -w 1800 --height 1500 --side top --perspective --zoom 0.95 $Q --rotate 315,0,25 -o t1.png MAIN.kicad_pcb
kicad-cli pcb render -w 1600 --height 1600 --side top --perspective --zoom 0.78 $Q --rotate 322,0,12 -o t3.png KEYPAD.kicad_pcb
kicad-cli pcb render -w 1500 --height 1650 --side top $Q --zoom 0.97 -o t4.png KEYPAD.kicad_pcb
