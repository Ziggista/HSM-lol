# One daughter board or the keypad: bash daughter.sh TPM32, W72, BLANK or KEYPAD. Same work folder as build.sh. NXP footprint from hsm-board-v4/kicad, project file from HSM5a.
N=$1; mkdir -p $N/hsm.pretty; cp v4k/hsm.pretty/NXP_SOT619* $N/hsm.pretty/; [ $N = KEYPAD ] && cp ../daughter-boards/keypad/kicad/hsm.pretty/SW_* $N/hsm.pretty/; cp v5/fp-lib-table $N/; sed "s/HSM5a/$N/g" v5/HSM5a.kicad_pro > $N/$N.kicad_pro
export DB=$N; python3 tools/gend_sch.py v4k/RP2354.kicad_sch lib $N/$N.kicad_sch || exit 1; chmod -R a+rwX .
docker run --rm --network none -e DB=$N -v $PWD:/w -w /w kicad/kicad:9.0 bash -c "cd $N; kicad-cli sch erc --severity-error --format json -o erc.json $N.kicad_sch; kicad-cli sch export netlist -o n.net $N.kicad_sch >/dev/null; kicad-cli sch export pdf -o schematic.pdf $N.kicad_sch >/dev/null; cd ..; python3 tools/gend_place.py && python3 tools/gend_pcb.py; cd $N; kicad-cli pcb drc --schematic-parity --severity-all --format json -o drc.json $N.kicad_pcb >/dev/null; kicad-cli pcb render --side top --background opaque -w 1200 --height 760 -o top.png $N.kicad_pcb >/dev/null 2>&1" 2>&1 | grep -v Font
python3 - $N <<'P'
import json,collections,sys
N=sys.argv[1]
for s in json.load(open(N+'/erc.json'))['sheets']:
    for v in s['violations']: print('ERC',v['description'],[i['description'] for i in v['items']])
d=json.load(open(N+'/drc.json'))
for k in('violations','unconnected_items','schematic_parity'):
    print(k,dict(collections.Counter((v['severity'],v['type']) for v in d[k])))
    for v in [v for v in d[k] if v['severity']=='error'][:8]: print('  ',v['type'],[(i['description'][:60],round(i['pos']['x']-40,1),round(110-i['pos']['y'],1)) for i in v['items']][:2])
P
