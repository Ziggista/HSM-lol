#!/usr/bin/env python3
"""One continuous CA life on two emulated "Large" boxes, with the PC tool.

Set-up, backup split, root, issuing CA, leaf, revocation, then the first box is
wiped with its switch and restored from two shares.  PINs are typed on the
emulated keys.  Throwaway keys only.  From a checkout of branch `firmware`:

    cd stm32u5 && cargo build --release -p emu
    python3 ../tools/sign-firmware.py target/thumbv8m.main-none-eabihf/release/emu
    python3 large-end-to-end.py /path/to/that/checkout

Needs qemu-system-arm and `cryptography` 47 or later.  Not shown by this: USB,
the SE052F, the W72, the chip's own hardware, and any two-letter command (none
exists).
"""
import builtins
import getpass
import importlib.util
import os
import pathlib
import sys
import tempfile
import time

FW = pathlib.Path(sys.argv[1]).resolve()
WORK = tempfile.mkdtemp(prefix="hsm-e2e-")
PINS, SENT = f"{WORK}/pins", f"{WORK}/sent"
os.environ.update(PICO2HSM_SIM_PINS=PINS, PICO2HSM_SIM_SENT=SENT)
USER, SO = "64A21F", "57621880ABCDEF01"
pathlib.Path(PINS).write_text(f"USER PIN={USER}\nSO PIN={SO}\n")
os.chdir(WORK)


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, FW / path)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


ca = load("mldsa_ca", "tools/python/mldsa-ca.py")
bridge = load("bridge", "pkcs11/tests/emulator_bridge.py")
from cryptography import x509  # noqa: E402

boxes = {n: bridge.Stm32u5(keys=True, number=n) for n in (1, 2)}
now = 1                          # the box that is plugged in
answers = []                     # to the tool's questions, in order


def connect(**_):
    box = boxes[now]

    def transmit(apdu):
        box.button(1)
        r = box.apdu(apdu)
        data = r[:-2]
        while r[-2] == 0x61:
            r = box.apdu(bytes.fromhex("00C00000000000"))
            data += r[:-2]
        return data, int.from_bytes(r[-2:], "big")
    assert transmit(bytes.fromhex("00A404000B") + ca.AID + b"\0")[1] == 0x9000
    return ca.Hsm(transmit)


def answer(_=""):
    a = answers.pop(0)
    return a() if callable(a) else a


ca.connect = connect
builtins.input = answer
getpass.getpass = lambda *_: "a long passphrase"


def tool(line):
    sys.argv = ["mldsa-ca.py", *line.split()]
    ca.main()


def step(name, *lines, box=None, ask=()):
    global now
    now = box or now
    answers[:] = ask
    start = time.time()
    for line in lines:
        tool(line)
    print(f"ok    box {now}: {name} ({time.time() - start:.0f} s)", flush=True)


def chain(cert, issuer):
    c, i = (x509.load_pem_x509_certificate(pathlib.Path(f).read_bytes()) for f in (cert, issuer))
    c.verify_directly_issued_by(i)
    print(f"ok    {cert} verifies under {issuer}")


def wipe_with_the_switch():
    d = boxes[1].d
    d.button(0)
    d.switches(keys=True, arm=True)
    d.wait_screen("ZEROISE ARMED")
    time.sleep(0.3)
    d.button(2)
    d.wait_wipe(40)
    d.button(0)
    d.wait_screen("ALL KEYS WIPED")
    assert d.left() == (0, 0, 0, 0)
    d.switches(keys=True)
    d.wait_up()
    d.switches(keys=True)
    print("ok    box 1: wiped with the switch and a 10 second hold, every memory blank", flush=True)


step("set up", "set-up", box=1, ask=["yes"])
step("set up", "set-up", box=2, ask=["yes"])
for n in "alice", "bob", "carol":
    tool(f"holder-key --name {n}")
step("split the backup key", "split --holder alice.pub --holder bob.pub --holder carol.pub", box=1, ask=["yes"])
step("root key and certificate", "keygen --key 1 --pub root.pub", "root --key 1 --cn Root --out root.pem")
step("back up the root key", "backup --key 1 --out root.wrapped")
step("issuing key and request", "keygen --key 2 --pub sub.pub", "csr --key 2 --cn Issuing --out sub.csr", box=2)
step("sign the issuing CA", "intermediate --key 1 --ca root.pem --csr sub.csr --out sub.pem", box=1)
chain("sub.pem", "root.pem")

from cryptography.hazmat.primitives import hashes, serialization  # noqa: E402
from cryptography.hazmat.primitives.asymmetric import ec  # noqa: E402
name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "web.lab")])
csr = (x509.CertificateSigningRequestBuilder().subject_name(name)
       .add_extension(x509.SubjectAlternativeName([x509.DNSName("web.lab")]), False)
       .sign(ec.generate_private_key(ec.SECP384R1()), hashes.SHA384()))
pathlib.Path("web.csr").write_bytes(csr.public_bytes(serialization.Encoding.PEM))
step("issue a certificate", "issue --key 2 --ca sub.pem --csr web.csr --purpose server --out web.pem", box=2)
chain("web.pem", "sub.pem")
step("revoke it", "crl --key 2 --ca sub.pem --revoke web.pem --out sub.crl")
crl = x509.load_pem_x509_crl(pathlib.Path("sub.crl").read_bytes())
web, sub = (x509.load_pem_x509_certificate(pathlib.Path(f).read_bytes()) for f in ("web.pem", "sub.pem"))
assert crl.is_signature_valid(sub.public_key()) and crl.get_revoked_certificate_by_serial_number(web.serial_number)
print("ok    the revocation list is signed and names it")

wipe_with_the_switch()
now = 1
try:
    connect().public_key(1)
except SystemExit:
    print("ok    box 1: the root key is gone")
else:
    raise SystemExit("the root key is still there")
step("set up again", "set-up", ask=["yes"])


def share(who):
    def reseal():
        answers.insert(0, "yes")
        tool(f"reseal --key {who}.key --share share-{who}.sealed --to board.pub --out {who}.new")
        return f"{who}.new"
    return reseal


step("restore from two of three shares", "restore --board-key board.pub", ask=[share("alice"), share("carol")])
step("import the root key", "import --key 1 root.wrapped")
step("sign with the restored root", "intermediate --key 1 --ca root.pem --csr sub.csr --out sub2.pem")
chain("sub2.pem", "root.pem")
sent = pathlib.Path(SENT).read_bytes() + b"".join(b.d.sent for b in boxes.values())
for p in USER, SO:
    assert p.encode() not in sent and bytes.fromhex(p) not in sent
print("ok    no PIN crossed the link\nPASS")
for b in boxes.values():
    b.d.close()
