#!/usr/bin/env python3
"""Play the sub CA ceremony (drawings 12 and 13) on four emulated boxes.

    python3 ceremony.py FIRMWARE [--walk] [--log FILE]

Runs the real firmware and the real `mldsa-ca.py`, and checks what each step
must give and what each must refuse.  --walk stops before every step and says
who does what, to rehearse with the people who will be there.  --log writes the
witness's log: every step, and the SHA-256 of every file it made.

Throwaway keys, PINs and passphrase only: they are in this file.

FIRMWARE is a checkout of branch `firmware`, built like this:

    cd stm32u5 && cargo build --release -p emu
    python3 ../tools/sign-firmware.py target/thumbv8m.main-none-eabihf/release/emu

Needs qemu-system-arm and `cryptography` 47 or later.  Not shown by this: USB,
the SE052F, the chip's own hardware, and a person pressing APPROVE (the
emulator does it at once).
"""
import argparse
import builtins
import contextlib
import datetime as dt
import getpass
import hashlib
import importlib.util
import io
import os
import pathlib
import sys
import tempfile
import time

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument("firmware", type=pathlib.Path)
ap.add_argument("--walk", action="store_true")
ap.add_argument("--log", type=lambda p: pathlib.Path(p).resolve())
args = ap.parse_args()
FW = args.firmware.resolve()
WORK = pathlib.Path(tempfile.mkdtemp(prefix="hsm-ceremony-"))
PINS, SENT = WORK / "pins", WORK / "sent"
os.environ.update(PICO2HSM_SIM_PINS=str(PINS), PICO2HSM_SIM_SENT=str(SENT))
USER, SO = "64A21F", "57621880ABCDEF01"
PINS.write_text(f"USER PIN={USER}\nSO PIN={SO}\n")
os.chdir(WORK)


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, FW / path)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


ca = load("mldsa_ca", "tools/python/mldsa-ca.py")
bridge = load("bridge", "pkcs11/tests/emulator_bridge.py")
from cryptography import x509  # noqa: E402
from cryptography.hazmat.primitives import hashes, serialization  # noqa: E402
from cryptography.hazmat.primitives.asymmetric import ec  # noqa: E402

NAMES = {"root": 1, "servers": 2, "people": 3, "spare": 4}
boxes = {n: bridge.Stm32u5(keys=True, number=i) for n, i in NAMES.items()}
now, answers, log, known = "root", [], [], {}
ask_person = builtins.input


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


def refused(line, why):
    """The tool, or the box, must say no, and for this reason."""
    try:
        tool(line)
    except SystemExit as e:
        assert why in str(e), f"refused for another reason: {e}"
    else:
        raise AssertionError(f"NOT refused: {line}")


def note(text):
    print(text, flush=True)
    log.append(text)


def heading(text):
    note(f"\n## {text}\n")


@contextlib.contextmanager
def step(who, what, box=None):
    """One line of the script: its work is the body."""
    global now
    now = box or now
    if args.walk:
        ask_person(f"\n{who}: {what}\n   ENTER when ready ")
    start, said = time.time(), io.StringIO()
    try:
        with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
            yield
    except BaseException:
        print(said.getvalue())
        raise
    assert not answers, f"questions never asked: {answers}"
    note(f"- [x] **{who}:** {what} ({time.time() - start:.0f} s)")
    for f in sorted(WORK.iterdir()):
        digest = hashlib.sha256(f.read_bytes()).hexdigest()
        if f not in (PINS, SENT) and f.suffix != ".key" and known.get(f.name) != digest:
            known[f.name] = digest
            note(f"  - `{f.name}` `{digest}`")


def cert(name):
    return x509.load_pem_x509_certificate((WORK / name).read_bytes())


def crl(name):
    return x509.load_pem_x509_crl((WORK / name).read_bytes())


def limits(name):
    """(path length, purposes) of a certificate."""
    e = cert(name).extensions
    return (e.get_extension_for_class(x509.BasicConstraints).value.path_length,
            set(e.get_extension_for_class(x509.ExtendedKeyUsage).value))


def request(cn, file):
    """A server or person makes their own key and request."""
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, cn)])
    csr = (x509.CertificateSigningRequestBuilder().subject_name(name)
           .add_extension(x509.SubjectAlternativeName([x509.DNSName(cn)]), False)
           .sign(ec.generate_private_key(ec.SECP384R1()), hashes.SHA384()))
    (WORK / file).write_bytes(csr.public_bytes(serialization.Encoding.PEM))


def reseal(who, to, out):
    def do():
        answers.insert(0, "yes")
        tool(f"reseal --key {who}.key --share share-{who}.sealed --to {to} --out {out}")
        return out
    return do


SERVER, CLIENT = (ca.PURPOSES[p] for p in ("server", "client"))
URLS = "--crl-url http://pki.lab/{0}.crl --issuer-url http://pki.lab/{0}.cer"
began = time.time()
note("# Sub CA ceremony: witness's log\n")
note(f"{dt.datetime.now(dt.timezone.utc):%Y-%m-%d %H:%M} UTC. **A rehearsal on emulated boxes with throwaway keys.**")

heading("Before: the root exists")
with step("Officer and operator", "set up the root box: SO-PIN, then user PIN, typed on it", "root"):
    answers[:] = ["yes"]
    tool("set-up")
with step("Operator", "make the root key and certificate"):
    tool("keygen --key 1 --pub root.pub")
    tool("root --key 1 --cn Lab-Root --out root.pem")

heading("1. Open")
for n in "servers", "people", "spare":
    with step("Officer and operator", f"set up the {n} box", n):
        answers[:] = ["yes"]
        tool("set-up")
with step("Holders", "Alice, Bob and Carol each make a key for their share"):
    for h in "alice", "bob", "carol":
        tool(f"holder-key --name {h}")

heading("2. Make the sub CA keys, one box each")
for n in "servers", "people":
    with step("Officer", f"split the {n} box's backup key 2 of 3", n):
        answers[:] = ["yes"]
        prefix = "share" if n == "servers" else "people-share"
        tool(f"split --holder alice.pub --holder bob.pub --holder carol.pub --out-prefix {prefix}")
    with step("Operator", f"make the {n} CA key, back it up, sign the request"):
        tool(f"keygen --key 2 --pub {n}.pub")
        tool(f"backup --key 2 --out {n}.wrapped")
        tool(f"csr --key 2 --cn Lab-{n.capitalize()}-CA --out {n}.csr")
with step("Holders", "each checks that their share fits and names the backup"):
    for h in "alice", "bob", "carol":
        tool(f"check --key {h}.key --share share-{h}.sealed --backup servers.wrapped")

heading("3. The root signs them")
with step("Witness", "a request changed on the way is noticed: other hash, and the root's tool refuses it", "root"):
    der = bytearray(x509.load_pem_x509_csr((WORK / "servers.csr").read_bytes()).public_bytes(serialization.Encoding.DER))
    at = der.index(b"Lab-Servers-CA")
    der[at:at + 3] = b"Bad"
    bad = x509.load_der_x509_csr(bytes(der)).public_bytes(serialization.Encoding.PEM)
    assert hashlib.sha256(bad).digest() != hashlib.sha256((WORK / "servers.csr").read_bytes()).digest()
    (WORK / "changed.csr").write_bytes(bad)
    refused("intermediate --key 1 --ca root.pem --csr changed.csr --out no.pem", "signature is not valid")
    assert not (WORK / "no.pem").exists()
    (WORK / "changed.csr").unlink()
for n, p in ("servers", "server"), ("people", "client"):
    with step("Operator", f"root certifies the {n} CA, for {p} certificates only"):
        tool(f"intermediate --key 1 --ca root.pem --csr {n}.csr --purpose {p} {URLS.format('root')} --out {n}.pem")
        cert(f"{n}.pem").verify_directly_issued_by(cert("root.pem"))
        assert limits(f"{n}.pem") == (0, {ca.PURPOSES[p]})
with step("Operator", "root publishes its first revocation list, empty"):
    tool("crl --key 1 --ca root.pem --days 180 --out root-1.crl")
    assert crl("root-1.crl").is_signature_valid(cert("root.pem").public_key()) and len(crl("root-1.crl")) == 0

heading("4. Prove that issuing is split")
request("web.lab", "web.csr")
request("ana.lab", "ana.csr")
with step("Operator", "the servers CA issues a server certificate", "servers"):
    tool(f"issue --key 2 --ca servers.pem --csr web.csr --purpose server {URLS.format('servers')} --out web.pem")
    cert("web.pem").verify_directly_issued_by(cert("servers.pem"))
    assert limits("web.pem")[1] == {SERVER}
with step("Witness", "it refuses a personal certificate, and a CA below itself"):
    refused("issue --key 2 --ca servers.pem --csr ana.csr --purpose client --out no.pem", "limited to some purposes")
    refused("intermediate --key 2 --ca servers.pem --csr people.csr --days 90 --purpose server --out no.pem", "level(s) of CAs")
with step("Operator", "the people CA issues a personal certificate", "people"):
    tool(f"issue --key 2 --ca people.pem --csr ana.csr --purpose client {URLS.format('people')} --out ana.pem")
    cert("ana.pem").verify_directly_issued_by(cert("people.pem"))
    assert limits("ana.pem")[1] == {CLIENT}
with step("Witness", "its box can't sign as the servers CA"):
    refused("issue --key 2 --ca servers.pem --csr web.csr --purpose server --out no.pem", "not for this key")

heading("5. Prove the backup, on the spare box")
with step("Holders", "one share is not enough", "spare"):
    answers[:] = [reseal("alice", "spare-1.pub", "alice-1.sealed"), ""]
    refused("restore --board-key spare-1.pub", "more shares are needed")
with step("Holders", "two of three shares open the backup"):
    answers[:] = [reseal("alice", "spare-2.pub", "alice-2.sealed"), reseal("carol", "spare-2.pub", "carol-2.sealed")]
    tool("restore --board-key spare-2.pub")
    tool("import --key 2 servers.wrapped")
with step("Operator", "the spare box signs as the servers CA"):
    tool(f"issue --key 2 --ca servers.pem --csr web.csr --purpose server {URLS.format('servers')} --out web-spare.pem")
    cert("web-spare.pem").verify_directly_issued_by(cert("servers.pem"))

with step("Officer", "wipe the spare box: switch 5, then hold APPROVE for 10 seconds"):
    d = boxes["spare"].d
    d.button(0)
    d.switches(keys=True, arm=True)
    d.wait_screen("ZEROISE ARMED")
    time.sleep(0.3)
    d.button(2)
    d.wait_wipe(40)
    d.button(0)
    d.wait_screen("ALL KEYS WIPED")
    assert d.left() == (0, 0, 0, 0)     # every memory is blank
    d.switches(keys=True)
    d.wait_up()

heading("6. Drill: the people box is stolen")
with step("Operator", "root revokes the people CA only", "root"):
    tool("crl --key 1 --ca root.pem --previous root-1.crl --revoke people.pem --days 180 --out root-2.crl")
    c = crl("root-2.crl")
    assert c.is_signature_valid(cert("root.pem").public_key())
    assert {r.serial_number for r in c} == {cert("people.pem").serial_number}

heading("7. ML-KEM: a secret for the box")
with step("Operator", "make an ML-KEM-1024 key, and certify it under the servers CA", "servers"):
    tool("keygen --key 4 --algorithm ml-kem-1024 --pub files.pub")
    tool("issue --key 2 --ca servers.pem --public-key files.pub --cn Lab-Files --purpose server --out files.pem")
with step("Operator", "the sender and the box get the same 32-byte secret"):
    secret, ct = serialization.load_pem_public_key((WORK / "files.pub").read_bytes()).encapsulate()
    (WORK / "files.ct").write_bytes(ct)
    tool("decapsulate --key 4 --ciphertext files.ct --out files.secret")
    assert (WORK / "files.secret").read_bytes() == secret
    (WORK / "files.secret").unlink()

heading("8. Close")
with step("Witness", "no PIN was in anything that crossed the cable"):
    sent = SENT.read_bytes() + b"".join(b.d.sent for b in boxes.values())
    for p in USER, SO:
        assert p.encode() not in sent and bytes.fromhex(p) not in sent
for b in boxes.values():
    b.d.close()
note(f"\n**PASS**, {time.time() - began:.0f} s.")
if args.log:
    args.log.write_text("\n".join(log) + "\n")
