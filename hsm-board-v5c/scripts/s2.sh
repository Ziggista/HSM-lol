time python3 -u tools/gen5c_pcb.py
python3 tools/w72_ground5c.py v5c/HSM5c.kicad_pcb v5c/hsm.pretty/NXP_SOT619-17_HVQFN48.kicad_mod
cd v5c;  kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM5c.kicad_pcb | tail -3
python3 - <<P
import json,collections
d=json.load(open('drc.json')); print(collections.Counter(v['type'] for v in d['violations'])); print('parity',len(d['schematic_parity'])); print('unconn',[[i['description'][:70] for i in v['items']] for v in d['unconnected_items']][:30])
for v in d['violations']:
    if 'silk' not in v['type'] and v['type']!='lib_footprint_issues': print(v['type'],v['description'][-60:],[(i['description'][:60],i['pos']) for i in v['items']])
P
