set -e; mkdir -p fab fabk out; rm -f fab/* fabk/*
cd /w/v5c
kicad-cli pcb export gerbers --layers F.Cu,In1.Cu,In2.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o /w/fab/ HSM5c.kicad_pcb >/dev/null
kicad-cli pcb export drill --excellon-separate-th -o /w/fab/ HSM5c.kicad_pcb >/dev/null; kicad-cli pcb export pos --format csv --units mm --side front -o /w/out/pos.csv HSM5c.kicad_pcb >/dev/null; ls /w/fab; head -4 /w/out/pos.csv

cd ../k5c; kicad-cli pcb export gerbers --layers F.Cu,B.Cu,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o /w/fabk/ HSM5c-keys.kicad_pcb >/dev/null; kicad-cli pcb export drill --excellon-separate-th -o /w/fabk/ HSM5c-keys.kicad_pcb >/dev/null; ls /w/fabk
