python3 tools/relabel5c.py; cd v5c; kicad-cli sch erc --severity-error --format json -o erc.json HSM5c.kicad_sch
kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM5c.kicad_pcb | tail -3
python3 - <<P
import json,collections
print('ERC',sum(len(s['violations']) for s in json.load(open('erc.json'))['sheets']))
d=json.load(open('drc.json')); print(collections.Counter(v['type'] for v in d['violations']),'parity',len(d['schematic_parity']),'unconn',len(d['unconnected_items']))
for v in d['violations']:
    if v['type']!='silk_edge_clearance': print(v['type'],[(i['description'][:60],i['pos']) for i in v['items']])
P
cd ..; bash s3.sh >/dev/null
