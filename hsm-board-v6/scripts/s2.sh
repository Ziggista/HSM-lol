time python3 -u tools/gen6_pcb.py
cd v6;  kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM6.kicad_pcb | tail -3
python3 - <<P
import json,collections
d=json.load(open('drc.json')); print(collections.Counter(v['type'] for v in d['violations'])); print('parity',len(d['schematic_parity'])); print('unconn',len(d['unconnected_items']),[[i['description'][:70] for i in v['items']] for v in d['unconnected_items']][:30])
for v in d['violations']:
    if 'silk' not in v['type'] and v['type']!='lib_footprint_issues': print(v['type'],v['description'][-60:],[(i['description'][:60],i['pos']) for i in v['items']])
P
