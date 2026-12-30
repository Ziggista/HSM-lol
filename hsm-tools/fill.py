import pcbnew,sys
P='/w/hsm/RP2354.kicad_pcb'; b=pcbnew.LoadBoard(P)
if len(sys.argv)>1: print('ses',pcbnew.ImportSpecctraSES(b,sys.argv[1]))
pcbnew.ZONE_FILLER(b).Fill(b.Zones()); b.Save(P)
