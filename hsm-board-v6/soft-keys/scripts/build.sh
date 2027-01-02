# Rebuilds the board. Run from the repository's top folder inside KiCad 9 (image kicad/kicad:9.0), with /tmp/pathfind built from pathfind.c
set -e; S=hsm-board-v6/soft-keys/scripts; K=hsm-board-v6/soft-keys/kicad; N=HSM6-soft-keys; O=hsm-board-v5c/keys/HSM5c-keys
python3 $S/sch.py $O.kicad_sch /usr/share/kicad/symbols $K/$N.kicad_sch
cp $O.kicad_pro $K/$N.kicad_pro; sed -i "s/HSM5c-keys/$N/g" $K/$N.kicad_pro
printf '(fp_lib_table\n  (version 7)\n  (lib (name "hsm")(type "KiCad")(uri "${KIPRJMOD}/hsm.pretty")(options "")(descr ""))\n)\n' > $K/fp-lib-table
kicad-cli sch erc --severity-error --format json -o /tmp/erc.json $K/$N.kicad_sch; kicad-cli sch export netlist -o /tmp/n.net $K/$N.kicad_sch
python3 $S/place.py $O.kicad_pcb $K; cp hsm-board-v5c/keys/HSM5c-keys.kicad_pro $K/$N.kicad_pro; sed -i "s/HSM5c-keys/$N/g" $K/$N.kicad_pro
python3 -u $S/route.py $K
