K=hsm-board-v6/soft-keys/kicad/HSM6-soft-keys
kicad-cli pcb drc --schematic-parity --severity-all --format json -o /tmp/drc.json $K.kicad_pcb
python3 - <<P
import json,collections
for s in json.load(open('/tmp/erc.json'))['sheets']:
    for v in s['violations']: print('ERC',v['description'],[i['description'] for i in v['items']])
d=json.load(open('/tmp/drc.json'))
for k in('violations','unconnected_items','schematic_parity'):
    print(k,dict(collections.Counter((v['severity'],v['type']) for v in d[k])))
    for v in d[k][:14]: print('  ',v['type'],v['description'][-50:],[(i['description'][:60],i['pos']) for i in v['items']][:2])
P
