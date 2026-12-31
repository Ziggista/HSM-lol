python3 tools/gen5c_sch.py v4k/RP2354.kicad_sch lib v5c/HSM5c.kicad_sch && cd v5c && kicad-cli sch erc --severity-error --format json -o erc.json HSM5c.kicad_sch; kicad-cli sch export netlist -o n.net HSM5c.kicad_sch >/dev/null; kicad-cli sch export pdf -o schematic.pdf HSM5c.kicad_sch >/dev/null; cd ..
python3 -u tools/gen5c_place.py
cd v5c;  kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM5c.kicad_pcb | tail -3
python3 - <<P
import json,collections
e=json.load(open('erc.json')); print('ERC',[ (v['type'],[i['description'] for i in v['items']]) for s in e['sheets'] for v in s['violations']][:12])
d=json.load(open('drc.json')); print(collections.Counter(v['type'] for v in d['violations'])); print('parity',[(v['type'],[i['description'] for i in v['items']]) for v in d['schematic_parity']][:6])
for v in d['violations']:
    if v['type'] in('courtyards_overlap','pth_inside_courtyard','npth_inside_courtyard','clearance','shorting_items','hole_clearance','solder_mask_bridge','copper_edge_clearance','hole_to_hole'): print(v['type'],[i['description'][:60] for i in v['items']])
P
kicad-cli pcb render --side bottom --width 1600 --height 1000 --zoom 1.3 --background opaque -o /w/bot.png HSM5c.kicad_pcb >/dev/null; kicad-cli pcb render --side top --width 1600 --height 1000 --zoom 1.3 --background opaque -o /w/top.png HSM5c.kicad_pcb >/dev/null
