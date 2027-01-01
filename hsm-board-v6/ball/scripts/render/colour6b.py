"""Read KiCad's STEP models with the colour of every face, for blender6b.py: KiCad's GLB export drops colours that sit on faces.
Usage: python colour6b.py W KICAD_3DMODELS    needs `pip install cadquery`, and models.json from boards6b.py in the folder W"""
import glob,json,os
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.TDocStd import TDocStd_Document
from OCP.TCollection import TCollection_ExtendedString
from OCP.XCAFDoc import XCAFDoc_DocumentTool,XCAFDoc_ColorSurf,XCAFDoc_ColorGen
from OCP.TDF import TDF_LabelSequence
from OCP.Quantity import Quantity_Color
from OCP.TopExp import TopExp_Explorer
from OCP.TopAbs import TopAbs_FACE,TopAbs_SOLID,TopAbs_REVERSED
from OCP.TopoDS import TopoDS
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRep import BRep_Tool
from OCP.TopLoc import TopLoc_Location
def read(f):
    d=TDocStd_Document(TCollection_ExtendedString('x')); r=STEPCAFControl_Reader(); r.SetColorMode(True); r.ReadFile(f); r.Transfer(d)
    st=XCAFDoc_DocumentTool.ShapeTool_s(d.Main()); ct=XCAFDoc_DocumentTool.ColorTool_s(d.Main()); L=TDF_LabelSequence(); st.GetFreeShapes(L); out={}
    def col(s,dflt=None):
        c=Quantity_Color()
        for t in(XCAFDoc_ColorSurf,XCAFDoc_ColorGen):
            if ct.GetColor(s,t,c): return tuple(round(v,3) for v in(c.Red(),c.Green(),c.Blue()))
        return dflt
    def faces(s,dc):
        e=TopExp_Explorer(s,TopAbs_FACE)
        while e.More():
            fc=TopoDS.Face_s(e.Current()); c=col(fc,dc) or (.5,.5,.5); loc=TopLoc_Location(); T=BRep_Tool.Triangulation_s(fc,loc); e.Next()
            if T is None: continue
            V,F=out.setdefault(c,([],[])); n=len(V); tr=loc.Transformation(); rev=fc.Orientation()==TopAbs_REVERSED
            for i in range(1,T.NbNodes()+1): p=T.Node(i).Transformed(tr); V.append((round(p.X(),4),round(p.Y(),4),round(p.Z(),4)))
            for i in range(1,T.NbTriangles()+1):
                a,b,g=T.Triangle(i).Get(); F.append((n+a-1,n+g-1,n+b-1) if rev else (n+a-1,n+b-1,n+g-1))
    for i in range(1,L.Length()+1):
        s=st.GetShape_s(L.Value(i)); BRepMesh_IncrementalMesh(s,.01,False,.2,True); e=TopExp_Explorer(s,TopAbs_SOLID); k=0
        while e.More(): faces(e.Current(),col(e.Current()) or col(s)); e.Next(); k+=1
        if not k: faces(s,col(s))
    return [dict(c=c,v=v,f=f) for c,(v,f) in out.items()]
R={}
import sys; W,K=sys.argv[1:3]; need={m for b in json.load(open(W+'/models.json')).values() for p in b.values() for m in p['models']}
for f in sorted(f for f in glob.glob(K+'/**/*.step',recursive=True) if os.path.basename(f) in need):
    R[os.path.basename(f)]=read(f); print(os.path.basename(f),[(m['c'],len(m['f'])) for m in R[os.path.basename(f)]])
json.dump(R,open(W+'/colour.json','w'))
