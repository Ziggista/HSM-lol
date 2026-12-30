set -e; cd /w/v4; rm -rf /w/fab; mkdir /w/fab; chmod 777 /w/fab
kicad-cli pcb export gerbers --layers F.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o /w/fab/ RP2354.kicad_pcb >/dev/null
kicad-cli pcb export drill --excellon-separate-th -o /w/fab/ RP2354.kicad_pcb >/dev/null
kicad-cli pcb export pos --format csv --units mm --side front -o /w/pos4.csv RP2354.kicad_pcb >/dev/null
kicad-cli sch erc --severity-error --format json -o /w/erc4e.json RP2354.kicad_sch | tail -2
kicad-cli sch export pdf -o /w/schematic4.pdf RP2354.kicad_sch >/dev/null
