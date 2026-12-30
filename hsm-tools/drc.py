import json,collections
d=json.load(open('/tmp/kc/hsm/drc.json'))
for k in('violations','unconnected_items','schematic_parity'):
    print(k,collections.Counter((x['severity'],x['type']) for x in d[k]))
    for x in d[k]: print('  ',x['type'],x['description'][:90],[i['description'][:60]+f"({i['pos']['x']:.2f},{i['pos']['y']:.2f})" for i in x['items']])
