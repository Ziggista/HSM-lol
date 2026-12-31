# Runs in the KiCad 9 container: docker run --rm -e KICAD9_3DMODEL_DIR=/r/3d -v WORK:/r -v PCB:/m kicad/kicad:9.0 bash /r/w/vc/export.sh
# WORK/3d holds KiCad's own models (gitlab.com/kicad/libraries/kicad-packages3D, 9.0.0), WORK/w/vc these scripts, attach_models.py and hsm-parts.3dshapes.
# One export at a time: KiCad gives every GLB export in a folder the same temporary file name.
cd /r/w/vc; python3 boards.py
O="-f -D HSM_PARTS_3D=/r/w/vc/hsm-parts.3dshapes --include-tracks --include-pads --include-zones --include-silkscreen --include-soldermask --user-origin 0x0mm"
for n in main screen all keys; do kicad-cli pcb export glb $O -o g_$n.glb g_$n.kicad_pcb; done
# 3D files for a case, without keycaps
O='-f --user-origin 40x110mm -D HSM_PARTS_3D=/r/w/vc/hsm-parts.3dshapes'; mkdir -p so
python3 - <<P 2>/dev/null
import pcbnew
b=pcbnew.LoadBoard('g_keys.kicad_pcb')
for f in b.GetFootprints():
    k=[m for m in f.Models() if 'Keycap' not in m.m_Filename]; f.Models().clear()
    for m in k: f.Models().push_back(m)
b.Save('g_keys_nocaps.kicad_pcb')
P
kicad-cli pcb export step $O -o so/main-board-with-screen.step g_screen.kicad_pcb 2>&1 | grep -iE 'error|not found|could not'
kicad-cli pcb export step $O -o so/key-board.step g_keys_nocaps.kicad_pcb 2>&1 | grep -iE 'error|not found|could not'
