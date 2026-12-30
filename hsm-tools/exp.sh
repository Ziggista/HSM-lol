set -e; rm -rf fab; mkdir fab
kicad-cli pcb export gerbers --layers F.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o fab/ RP2354.kicad_pcb
kicad-cli pcb export drill --excellon-separate-th -o fab/ RP2354.kicad_pcb
kicad-cli pcb export pos --format csv --units mm --side front -o pos.csv RP2354.kicad_pcb
kicad-cli sch erc --severity-error --format json -o erc.json RP2354.kicad_sch
kicad-cli sch export pdf -o schematic.pdf RP2354.kicad_sch
