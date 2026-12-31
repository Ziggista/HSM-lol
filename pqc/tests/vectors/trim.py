"""Cut NIST ACVP internalProjection files down to what tests/acvp.rs needs.

usage: python3 -I trim.py ML-DSA-65|ML-DSA-87 <keyGen.json> <sigGen-tr1.json> <sigVer.json> <out.json>
       python3 -I trim.py ML-KEM-768|ML-KEM-1024 <keyGen.json> <encapDecap-tr1.json> <out.json>
"""
import json, sys
name, kg, *more, out = sys.argv[1:]
groups = lambda f: [g for g in json.load(open(f))["testGroups"] if g["parameterSet"] == name]
def usable(g):
    return g["externalMu"] or (g["signatureInterface"], g["preHash"]) == ("external", "pure")
def pick(t, *names):
    return {n: t[n] for n in names if n in t}
def cut(f, wanted, *names):
    return [pick(t, "tcId", *names) for g in groups(f) if wanted(g) for t in g["tests"]]
r = {"source": f"usnistgov/ACVP-Server v1.1.0.43, {name} groups"}
if name.startswith("ML-DSA"):
    sg, sv = more
    r["keyGen"] = cut(kg, lambda g: True, "seed", "pk")
    r["sigGen"] = cut(sg, usable, "seed", "pk", "message", "context", "mu", "rnd", "signature")
    r["sigVer"] = cut(sv, usable, "testPassed", "pk", "message", "context", "mu", "signature")
else:
    of = lambda f: lambda g: g["function"] == f
    r["keyGen"] = cut(kg, lambda g: True, "d", "z", "ek")
    r["encap"] = cut(*more, of("encapsulation"), "ek", "m", "c", "k")
    r["decap"] = cut(*more, of("decapsulation"), "d", "z", "dk", "c", "k", "reason")
    r["ekCheck"] = cut(*more, of("encapsulationKeyCheck"), "ek", "testPassed")
json.dump(r, open(out, "w"), separators=(",", ":"))
print({k: len(v) for k, v in r.items() if k != "source"})
