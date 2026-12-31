N=HSM5c-keys; python3 tools/keys5c_sch.py v4k/RP2354.kicad_sch lib k5c/$N.kicad_sch || exit 1
cd k5c; kicad-cli sch erc --severity-error --format json -o erc.json $N.kicad_sch; kicad-cli sch export netlist -o n.net $N.kicad_sch >/dev/null; kicad-cli sch export pdf -o schematic.pdf $N.kicad_sch >/dev/null; cd ..; python3 tools/keys5c_place.py && python3 tools/keys5c_pcb.py; cd k5c; kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json $N.kicad_pcb >/dev/null
for s in top bottom; do kicad-cli pcb render --side $s --background opaque --width 1000 --height 1000 -o ../k$s.png $N.kicad_pcb >/dev/null; done
python3 - <<P
import json,collections
for s in json.load(open('erc.json'))['sheets']:
    for v in s['violations']: print('ERC',v['description'],[i['description'] for i in v['items']])
d=json.load(open('drc.json'))
for k in('violations','unconnected_items','schematic_parity'):
    print(k,dict(collections.Counter((v['severity'],v['type']) for v in d[k])))
    for v in [v for v in d[k] if v['severity']=='error'][:8]: print('  ',v['type'],v['description'][-50:],[(i['description'][:60],i['pos']) for i in v['items']][:2])
P
