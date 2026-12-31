"""Put the labels of silk5c.py back on a routed board, without routing it again. Runs in the KiCad 9 container."""
import sys; sys.path.insert(0,'tools')
import pcbnew
from design5c import P
mm=pcbnew.FromMM; XY=lambda x,y:pcbnew.VECTOR2I(mm(round(40+x,4)),mm(round(110-y,4)))
b=pcbnew.LoadBoard('v5c/HSM5c.kicad_pcb'); [b.Delete(t) for t in list(b.GetDrawings()) if t.GetClass()=='PCB_TEXT']
def st(t,x,y,s=.8,rot=0,l=pcbnew.F_SilkS):
    q=pcbnew.PCB_TEXT(b); q.SetText(t); q.SetPosition(XY(x,y)); q.SetLayer(l); q.SetTextSize(pcbnew.VECTOR2I(mm(s),mm(s))); q.SetTextThickness(mm(max(.1,s*.15))); q.SetTextAngleDegrees(rot); q.SetMirrored(l==pcbnew.B_SilkS); b.Add(q)
exec(open('tools/silk5c.py').read()); b.Save('v5c/HSM5c.kicad_pcb')
