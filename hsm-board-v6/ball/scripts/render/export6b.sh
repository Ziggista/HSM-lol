# Runs in the KiCad 9 container (kicad/kicad:9.0-full, which has KiCad's 3D models): /m is the board's kicad folder, /r/w these scripts, attach_models.py and hsm-parts.3dshapes.
# One export at a time: KiCad gives every GLB export in a folder the same temporary file name.
cd /r/w; python3 boards6b.py
O="-f -D HSM_PARTS_3D=/r/w/hsm-parts.3dshapes --include-tracks --include-pads --include-zones --include-silkscreen --include-soldermask --user-origin 0x0mm"
for n in main screen; do kicad-cli pcb export glb $O -o g_$n.glb g_$n.kicad_pcb; done
