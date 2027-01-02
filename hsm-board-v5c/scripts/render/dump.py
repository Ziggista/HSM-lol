"""Every track and via of the main board as JSON, in mm from its lower left corner. Runs in the KiCad 9 container.
Usage: python3 dump.py board.kicad_pcb out.json [y of the board's lower edge, 110 if left out]"""
import pcbnew,json,sys
b=pcbnew.LoadBoard(sys.argv[1]); T=pcbnew.ToMM; Y=float(sys.argv[3]) if len(sys.argv)>3 else 110; at=lambda p:(round(T(p.x)-40,3),round(Y-T(p.y),3)); L=[]
for t in b.GetTracks():
    n=t.GetNetname().lstrip('/')
    L.append(['via',n,*at(t.GetPosition())] if t.GetClass()=='PCB_VIA' else [b.GetLayerName(t.GetLayer()),n,*at(t.GetStart()),*at(t.GetEnd()),T(t.GetWidth())])
pads=[]
for f in b.GetFootprints():
    for p in f.Pads():
        if p.GetNetCode():
            q=p.GetBoundingBox(); x0,y0=at(q.GetOrigin()); x1,y1=at(q.GetEnd()); pads.append([p.GetNetname().lstrip('/'),x0,y0,x1,y1,f.GetReference()])
json.dump({'tracks':L,'pads':pads},open(sys.argv[2],'w')); print(len(L),'tracks and vias',len(pads),'pads')
