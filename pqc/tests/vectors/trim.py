"""Cut NIST ACVP internalProjection files down to what tests/acvp.rs needs.

usage: python3 -I trim.py <keyGen.json> <sigGen-tr1.json> <sigVer.json> <out.json>
"""
import json, sys
kg, sg, sv, out = sys.argv[1:]
groups = lambda f: [g for g in json.load(open(f))["testGroups"] if g["parameterSet"] == "ML-DSA-65"]
def usable(g):
    return g["externalMu"] or (g["signatureInterface"], g["preHash"]) == ("external", "pure")
def pick(t, *names):
    return {n: t[n] for n in names if n in t}
r = {
    "source": "usnistgov/ACVP-Server v1.1.0.43, ML-DSA-65 groups",
    "keyGen": [pick(t, "tcId", "seed", "pk") for g in groups(kg) for t in g["tests"]],
    "sigGen": [pick(t, "tcId", "seed", "pk", "message", "context", "mu", "rnd", "signature")
               for g in groups(sg) if usable(g) for t in g["tests"]],
    "sigVer": [pick(t, "tcId", "testPassed", "pk", "message", "context", "mu", "signature")
               for g in groups(sv) if usable(g) for t in g["tests"]],
}
json.dump(r, open(out, "w"), separators=(",", ":"))
print({k: len(v) for k, v in r.items() if k != "source"})
