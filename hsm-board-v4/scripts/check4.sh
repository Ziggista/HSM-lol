python3 tools/gen4_pcb.py 2>&1 | grep -vE 'leak|Font'
python3 -c "
import pcbnew
b=pcbnew.LoadBoard('v4/RP2354.kicad_pcb'); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save('v4/RP2354.kicad_pcb')" >/dev/null 2>&1
cd v4; kicad-cli pcb drc --schematic-parity --severity-all --format json -o /w/drc4.json RP2354.kicad_pcb | tail -3
kicad-cli pcb render --side top -w 3000 --height 1900 -o /w/top4.png RP2354.kicad_pcb >/dev/null 2>&1
