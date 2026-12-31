"""Add C85, 100 nF beside the W72's pin 22 (1.8 V), to an already routed board and its schematic, without routing again. Runs in the KiCad 9 container from the folder that holds tools/ and v5c/:
python3 tools/add_c85.py <schematic freshly made by gen5c_sch.py> v5c/HSM5c.kicad_sch v5c/HSM5c.kicad_pcb"""
import sys,re; sys.path.insert(0,'tools')
import pcbnew
from design5c import P
new,sch,pcb=sys.argv[1:4]; N=open(new).read(); S=open(sch).read(); assert '"C85"' not in S
B=re.findall(r'\t\(symbol\n.*?\n\t\)\n|\t\(label .*?\n\t\)\n',N[N.index('\n\t)\n',N.index('(lib_symbols')):],re.S)
i=next(i for i,x in enumerate(B) if '(reference "C85")' in x); add=B[i:i+3]; assert sum('W_SYS' in x for x in add)==1 and sum('power:GND' in x for x in add)==1
n=max(int(x) for x in re.findall(r'#PWR(\d+)',S))+1; add=[re.sub(r'#PWR\d+',f'#PWR{n:03d}',x) for x in add]
j=S.index('\t(sheet_instances'); open(sch,'w').write(S[:j]+''.join(add)+S[j:])
uid=re.search(r'\n\t\t\(uuid "([^"]+)"',add[0])[1]
mm=pcbnew.FromMM; b=pcbnew.LoadBoard(pcb); sym,val,fp,mpn,lcsc,x,y,rot,nets,bom=P['C85']; X=lambda x,y:pcbnew.VECTOR2I(mm(round(40+x,4)),mm(round(110-y,4)))
lib,name=fp.split(':'); f=pcbnew.FootprintLoad(f'/usr/share/kicad/footprints/{lib}.pretty',name); f.SetFPID(pcbnew.LIB_ID(lib,name)); f.SetReference('C85'); f.SetValue(val); b.Add(f); f.SetPosition(X(x,y)); f.SetOrientationDegrees(rot); f.SetPath(pcbnew.KIID_PATH('/'+uid))
for k,v in(('MPN',mpn),('LCSC',lcsc)): f.SetField(k,v); f.GetFieldByName(k).SetVisible(False)
f.Value().SetVisible(False); f.Reference().SetVisible(False)
net={'1':b.FindNet('/W_SYS'),'2':b.FindNet('GND')}; pad={}
for p in f.Pads(): p.SetNet(net[p.GetNumber()]); pad[p.GetNumber()]=p.GetPosition()
def tr(a,c,w,n): t=pcbnew.PCB_TRACK(b); t.SetStart(a); t.SetEnd(c); t.SetWidth(mm(w)); t.SetLayer(pcbnew.F_Cu); t.SetNet(n); b.Add(t)
tr(X(56+1.8,7.6-3.9),pad['1'],.25,net['1'])                     # from the bend in pin 22's track
g=X(56+1.8,7.6-6.95); tr(pad['2'],g,.25,net['2']); v=pcbnew.PCB_VIA(b); v.SetPosition(g); v.SetWidth(mm(.5)); v.SetDrill(mm(.3)); v.SetNet(net['2']); b.Add(v)
b.BuildConnectivity(); pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(pcb); print('C85 at',x,y,'pad to pin 22, mm',round((pad['1'].y-X(57.75,7.6-3.4625).y)/1e6,2))
