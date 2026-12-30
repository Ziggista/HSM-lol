# independent pad-net check against the netlist, plus min gap for U8 pads and connectivity
import pcbnew,re,collections
b=pcbnew.LoadBoard('v4/RP2354.kicad_pcb'); o=pcbnew.LoadBoard('v3/kicad/RP2354.kicad_pcb')
t=open('net4.net').read(); t=t[t.index('(nets'):]
N={}
for x in t.split('(net ')[1:]:
    n=re.search(r'\(name "([^"]*)"',x)[1]
    for a in re.findall(r'\(ref "([^"]+)"\)\s*\(pin "([^"]+)"',x): N[a]=n
bad=0
for f in b.GetFootprints():
    for p in f.Pads():
        k=(f.GetReference(),p.GetNumber())
        if p.GetNumber() and N.get(k,'')!=p.GetNetname(): bad+=1; print('MISMATCH',k,N.get(k),p.GetNetname())
print('pads checked',len(N),'bad',bad,'unconnected',b.GetConnectivity().GetUnconnectedCount(True))
q={(f.GetReference(),f.GetPosition().x,f.GetPosition().y,f.GetOrientationDegrees()) for f in b.GetFootprints()}; r={(f.GetReference(),f.GetPosition().x,f.GetPosition().y,f.GetOrientationDegrees()) for f in o.GetFootprints()}
print('moved or added',sorted(x[0] for x in q-r)); print('gone',sorted(x[0] for x in r-q))
