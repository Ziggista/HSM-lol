# Rebuild "Large" (version 5a) from design5a.py. The steps were run one by one, not as this one script. Run in an empty work folder that holds:
#   tools/  these scripts and hsm-board-v5/scripts (design5.py, k.py, pathfind.c)
#   v4k/  a copy of hsm-board-v4/kicad (its outline and symbols are reused)
#   lib/    MCU_ST_STM32U5, Connector, Device, Memory_Flash, Interface_UART, Jumper, Connector_Generic and Switch .kicad_sym from KiCad 9, and HSM5A.kicad_sym from here
#   v5/     a copy of hsm-board-v5a/kicad
# Needs docker with kicad/kicad:9.0, gcc, and gerbonara for gerb5a.py.
set -e; mkdir -p fab5 out5; chmod -R a+rwX .; K="docker run --rm --network none -v $PWD:/w -w /w kicad/kicad:9.0 bash -c"
gcc -O2 -static -o pathfind tools/pathfind.c -lm
python3 tools/gen5a_sch.py v4k/RP2354.kicad_sch lib v5/HSM5a.kicad_sch
$K 'cd v5; kicad-cli sch erc --severity-error --format json -o erc.json HSM5a.kicad_sch; kicad-cli sch export netlist -o n.net HSM5a.kicad_sch; kicad-cli sch export pdf -o schematic.pdf HSM5a.kicad_sch'
$K 'python3 tools/gen5a_place.py; python3 tools/gen5a_pcb.py; cd v5; kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM5a.kicad_pcb
kicad-cli pcb export gerbers --layers F.Cu,In1.Cu,In2.Cu,B.Cu,F.Paste,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,Edge.Cuts --subtract-soldermask -o /w/fab5/ HSM5a.kicad_pcb
kicad-cli pcb export drill --excellon-separate-th -o /w/fab5/ HSM5a.kicad_pcb; kicad-cli pcb export pos --format csv --units mm --side front -o /w/out5/pos.csv HSM5a.kicad_pcb'
python3 tools/gen5a_fab.py out5/pos.csv v5/HSM5a.kicad_pcb out5; python3 tools/gerb5a.py
