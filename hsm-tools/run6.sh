python3 ../polish2.py 2>&1 | grep -vE 'leak|Font'
kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json RP2354.kicad_pcb >/dev/null
kicad-cli sch export netlist -o net.net RP2354.kicad_sch >/dev/null
kicad-cli sch erc --severity-all --format json -o erc_all.json RP2354.kicad_sch >/dev/null
kicad-cli sch export pdf -o schematic.pdf RP2354.kicad_sch >/dev/null
kicad-cli pcb render --side top -w 3600 --height 2160 -o top3d.png RP2354.kicad_pcb >/dev/null 2>&1
