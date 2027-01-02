#!/usr/bin/env python3
"""Play the commands of drawings 16 and 17 on two emulated version 6 boards.

    U5_BOOT_KEY=KEYNAME python3 from_blank.py FIRMWARE

FIRMWARE is a checkout of branch `firmware`, built like this:

    cd stm32h7 && cargo build --release -p emu-loader-h7 && cargo build --release -p emu-h7

KEYNAME is the test boot key, without `.seed`.  Needs qemu-system-arm and
`cryptography` 47 or later.  It starts after the first loading, which
stm32h7/tests/test_first_load.py covers, and stops before OpenBao.
Throwaway keys and PINs only.  Not shown: USB, the SE052F itself, and a person
pressing APPROVE (the emulator does it at once).
"""
import builtins, contextlib, getpass, hashlib, importlib.util, io, os, pathlib, sys, tempfile, time
FW=pathlib.Path(sys.argv[1]).resolve(); WORK=pathlib.Path(tempfile.mkdtemp(prefix="blank-"))
PINS,SENT=WORK/"pins",WORK/"sent"; SENT.write_bytes(b"")
os.environ.update(PICO2HSM_SIM_PINS=str(PINS),PICO2HSM_SIM_SENT=str(SENT))
USER,SO="64A21F","57621880ABCDEF01"; PINS.write_text(f"USER PIN={USER}\nSO PIN={SO}\n")
sys.path.insert(0,str(FW/"stm32h7/tests"))
def load(n,p):
    s=importlib.util.spec_from_file_location(n,FW/p); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
import board
ca=load("mldsa_ca","tools/python/mldsa-ca.py"); br=load("bridge","pkcs11/tests/emulator_bridge.py")
from cryptography import x509
img=board.make(1)
class Box(br.Stm32u5):
    def __init__(s,n):
        s.d=board.Board(img,n); s.button=s.d.button; s.keys=True; s.d.switches(keys=True)
boxes={"root":Box(1),"issuing":Box(2)}; now="root"; answers=[]
os.chdir(WORK)
def connect(**_):
    b=boxes[now]
    def t(a):
        b.button(1); r=b.apdu(a); d=r[:-2]
        while r[-2]==0x61: r=b.apdu(bytes.fromhex("00C00000000000")); d+=r[:-2]
        return d,int.from_bytes(r[-2:],"big")
    assert t(bytes.fromhex("00A404000B")+ca.AID+b"\0")[1]==0x9000
    return ca.Hsm(t)
ca.connect=connect
builtins.input=lambda p="": (print("ASKED",p), answers.pop(0) if answers else "yes")[1]
getpass.getpass=lambda p="",*_: (print("GETPASS",p), SO if "SO" in p else USER if "PIN" in p else "a long passphrase")[1]
def tool(w,line):
    global now; now=w; t=time.time(); out=io.StringIO(); sys.argv=["mldsa-ca.py",*line.split()]
    try:
        with contextlib.redirect_stdout(out): ca.main()
        r="ok"
    except SystemExit as e: raise AssertionError(f"{line}: {e}")
    print(f"[{w}] {line}: {r} ({time.time()-t:.0f} s)\n   "+out.getvalue().strip().replace("\n","\n   "),flush=True)
def both(w,pre):
    tool(w,"set-up"); tool(w,"status")
    tool(w,f"split --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub --out-prefix {pre}")
for h in "alice","bob","carol": tool("root",f"holder-key --name {h}")
U="--crl-url http://pki.lab/root.crl --issuer-url http://pki.lab/root.cer"
both("root","root-share")
for l in ["keygen --key 1 --pub root.pub","root --key 1 --cn Lab-Root --out root.pem","backup --key 1 --out key1.wrapped","crl --key 1 --ca root.pem --days 180 --out root-1.crl"]: tool("root",l)
both("issuing","issuing-share")
for l in ["keygen --key 2 --pub issuing.pub","backup --key 2 --out key2.wrapped","csr --key 2 --cn Lab-Issuing-CA --out issuing.csr"]: tool("issuing",l)
tool("root",f"intermediate --key 1 --ca root.pem --csr issuing.csr --out issuing.pem {U}")
r=x509.load_pem_x509_certificate((WORK/"root.pem").read_bytes()); i=x509.load_pem_x509_certificate((WORK/"issuing.pem").read_bytes())
i.verify_directly_issued_by(r); print("issuing.pem verifies against root.pem")
sent=SENT.read_bytes(); assert USER.encode() not in sent and SO.encode() not in sent; print("no PIN was sent over the cable")
tool("issuing","pins-from pc"); boxes["issuing"].d.restart(); boxes["issuing"].d.switches(keys=True)
tool("issuing","touch --key 2 off"); tool("issuing","status"); tool("issuing","csr --key 2 --cn Again --out again.csr")
assert USER.encode() in SENT.read_bytes(); print("after pins-from pc, the PIN does cross the cable")
for b in boxes.values(): b.d.close()
print("PASS")
