set -e; mkdir -p fab out; rm -f fab/*; cd v6
kicad-cli pcb export gerbers --layers F.Cu,In1.Cu,In2.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o ../fab/ HSM6B.kicad_pcb >/dev/null
kicad-cli pcb export drill --excellon-separate-th -o ../fab/ HSM6B.kicad_pcb >/dev/null; kicad-cli pcb export pos --format csv --units mm --side front -o ../out/pos.csv HSM6B.kicad_pcb >/dev/null
kicad-cli sch export pdf -o schematic.pdf HSM6B.kicad_sch >/dev/null
for s in top bottom; do kicad-cli pcb render --side $s --width 2000 --height 1200 --zoom 1.5 --quality basic -o ../out/$s.png HSM6B.kicad_pcb >/dev/null; done
cd ..; python3 tools/gen6b_fab.py out/pos.csv v6/HSM6B.kicad_pcb fab; ls fab
