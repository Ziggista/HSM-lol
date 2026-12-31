set -e; mkdir -p fab out; rm -f fab/*; cd v6
kicad-cli pcb export gerbers --layers F.Cu,In1.Cu,In2.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o ../fab/ HSM6.kicad_pcb >/dev/null
kicad-cli pcb export drill --excellon-separate-th -o ../fab/ HSM6.kicad_pcb >/dev/null; kicad-cli pcb export pos --format csv --units mm --side front -o ../out/pos.csv HSM6.kicad_pcb >/dev/null; ls ../fab
