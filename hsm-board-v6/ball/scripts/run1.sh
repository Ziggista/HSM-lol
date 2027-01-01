set -e; python3 tools/mklib6b.py lib; python3 tools/gen6b_sch.py v4k/RP2354.kicad_sch lib v6/HSM6B.kicad_sch
cd v6; kicad-cli sch erc --severity-error --format json -o erc.json HSM6B.kicad_sch|tail -1; kicad-cli sch export netlist -o n.net HSM6B.kicad_sch >/dev/null; cd ..; python3 -u tools/gen6b_place.py
cp HSM6B.kicad_pro.good v6/HSM6B.kicad_pro; cd v6; kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM6B.kicad_pcb | tail -1
python3 - <<P
import json,collections
e=json.load(open('erc.json')); print('ERC',[ (v['type'],[i['description'] for i in v['items']]) for s in e['sheets'] for v in s['violations']][:12])
d=json.load(open('drc.json')); print(collections.Counter(v['type'] for v in d['violations'])); print('parity',[(v['type'],[i['description'] for i in v['items']]) for v in d['schematic_parity']][:6])
for v in d['violations']:
    if v['type'] in('courtyards_overlap','clearance','shorting_items','hole_clearance','copper_edge_clearance','hole_to_hole'): print(v['type'],[i['description'][:60] for i in v['items']])
P
