python3 ../pads.py 2>&1 | grep -vE 'leak|Font'; sed 's#/w/hsm/#/w/v3/#' ../fill.py > /tmp/f.py; python3 /tmp/f.py >/dev/null 2>&1
kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json RP2354.kicad_pcb >/dev/null
kicad-cli sch export netlist -o net.net RP2354.kicad_sch >/dev/null
kicad-cli pcb render --side top -w 3600 --height 2160 -o top3d.png RP2354.kicad_pcb >/dev/null 2>&1
