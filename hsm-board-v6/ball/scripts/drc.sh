cp HSM6B.kicad_pro.good v6/HSM6B.kicad_pro; cd v6;  kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json HSM6B.kicad_pcb | tail -1
python3 - <<P
import json,collections
d=json.load(open('drc.json')); print(collections.Counter(v['type'] for v in d['violations'])); print('parity',len(d['schematic_parity'])); print('unconn',len(d['unconnected_items']),[[i['description'][:60] for i in v['items']] for v in d['unconnected_items']][:30])
n=0
for v in d['violations']:
    if 'silk' not in v['type'] and v['type'][:13]!='lib_footprint':
        n+=1
        if n<45: print(v['type'],v['description'][-46:],[(i['description'][:50],i['pos']['x']-40,110-i['pos']['y']) for i in v['items']])
P
