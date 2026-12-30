#!/usr/bin/env python3
"""ML-DSA-65 certificates and DKEK shares with a pico2hsm (feature `mldsa`).

  mldsa-ca.py keygen  --key 1 --pub ca.pub
  mldsa-ca.py root    --key 1 --cn "Lab Root" --days 3650 --out root.pem
  mldsa-ca.py issue   --key 1 --ca root.pem --csr leaf.csr --days 90 --out leaf.pem
  mldsa-ca.py split   --threshold 2 --shares 3 --out-prefix share
  mldsa-ca.py restore share1.bin share3.bin
  mldsa-ca.py backup  --key 1 --out key1.wrapped
  mldsa-ca.py import  --key 1 key1.wrapped
  mldsa-ca.py health  --check

PINs are asked for, never taken from the command line.  `split` writes each
share to its own file: whoever holds T of them can open every backup, so
run it on a clean offline computer and move each file to its keeper.

Needs `cryptography` 47 or later (ML-DSA) and `pyscard`.
"""
import argparse
import datetime as dt
import getpass
import hashlib
import os
import sys

from cryptography import x509
from cryptography.hazmat.primitives import serialization

PK_LEN, SIG_LEN = 1952, 3309
# Largest message one command can carry; longer ones go as µ.
MAX_MESSAGE = 4000
OID_MLDSA65 = bytes.fromhex("0609608648016503040312")


# --- DER -------------------------------------------------------------------

def der(tag, *parts):
    body = b"".join(parts)
    n = len(body)
    if n < 0x80:
        return bytes([tag, n]) + body
    size = (n.bit_length() + 7) // 8
    return bytes([tag, 0x80 | size]) + n.to_bytes(size, "big") + body


def integer(v):
    return der(0x02, v.to_bytes(v.bit_length() // 8 + 1, "big"))


def when(t):
    if t.year < 2050:
        return der(0x17, t.strftime("%y%m%d%H%M%SZ").encode())
    return der(0x18, t.strftime("%Y%m%d%H%M%SZ").encode())


ALG = der(0x30, OID_MLDSA65)  # RFC 9881: no parameters


def spki(pk):
    return der(0x30, ALG, der(0x03, b"\0" + pk))


def extension(ext, critical):
    return der(0x30, der(0x06, _oid(ext.oid)), der(0x01, b"\xff") if critical else b"",
               der(0x04, ext.public_bytes()))


def _oid(o):
    arcs = [int(x) for x in o.dotted_string.split(".")]
    out = bytearray()
    for v in [arcs[0] * 40 + arcs[1], *arcs[2:]]:
        chunk = [v & 0x7F]
        while v := v >> 7:
            chunk.append(0x80 | v & 0x7F)
        out += bytes(reversed(chunk))
    return bytes(out)


def key_id(public_key_info):
    # RFC 5280 4.2.1.2 method 1: SHA-1 of the public key bits.
    return x509.SubjectKeyIdentifier.from_public_key(
        serialization.load_der_public_key(public_key_info)).digest


def certificate(sign, issuer, subject, public_key_info, days, issuer_key_id, ca, path_len=None):
    """A v3 certificate; `sign(tbs)` returns the ML-DSA-65 signature."""
    now = dt.datetime.now(dt.timezone.utc).replace(microsecond=0)
    usage = dict.fromkeys(("digital_signature", "content_commitment", "key_encipherment",
                           "data_encipherment", "key_agreement", "key_cert_sign", "crl_sign",
                           "encipher_only", "decipher_only"), False)
    usage.update({"key_cert_sign": True, "crl_sign": True} if ca else {"digital_signature": True})
    exts = [
        extension(x509.BasicConstraints(ca=ca, path_length=path_len), True),
        extension(x509.KeyUsage(**usage), True),
        extension(x509.SubjectKeyIdentifier(key_id(public_key_info)), False),
        extension(x509.AuthorityKeyIdentifier(issuer_key_id, None, None), False),
    ]
    tbs = der(0x30,
              der(0xA0, integer(2)),
              integer(int.from_bytes(os.urandom(16), "big") >> 1 | 1),
              ALG,
              issuer.public_bytes(),
              der(0x30, when(now), when(now + dt.timedelta(days=days))),
              subject.public_bytes(),
              public_key_info,
              der(0xA3, der(0x30, *exts)))
    return x509.load_der_x509_certificate(der(0x30, tbs, ALG, der(0x03, b"\0" + sign(tbs))))


def external_mu(pk, message):
    """FIPS 204 µ for pure ML-DSA with an empty context."""
    tr = hashlib.shake_256(pk).digest(64)
    return hashlib.shake_256(tr + b"\0\0" + message).digest(64)


def root(hsm, key, cn, days):
    pk = hsm.public_key(key)
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, cn)])
    info = spki(pk)
    return certificate(lambda m: hsm.sign(key, pk, m), name, name, info, days, key_id(info), True)


def issue(hsm, key, ca, csr, days):
    if not csr.is_signature_valid:
        raise SystemExit("the CSR's signature is not valid")
    pk = hsm.public_key(key)
    ca_info = ca.public_key().public_bytes(serialization.Encoding.DER,
                                           serialization.PublicFormat.SubjectPublicKeyInfo)
    if ca_info != spki(pk):
        raise SystemExit("the CA certificate is not for this key")
    info = csr.public_key().public_bytes(serialization.Encoding.DER,
                                         serialization.PublicFormat.SubjectPublicKeyInfo)
    return certificate(lambda m: hsm.sign(key, pk, m), ca.subject, csr.subject, info, days,
                       key_id(ca_info), False)


# --- Device ----------------------------------------------------------------

def so_pin(text):
    """The card's 8-byte SO-PIN, typed as 16 hex digits (as in OpenSC)."""
    # Checked here: the card counts every wrong attempt.
    try:
        if len(text) == 16:
            return bytes.fromhex(text)
    except ValueError:
        pass
    raise SystemExit("the SO-PIN is 16 hex digits")


class Hsm:
    def __init__(self, transmit):
        self._transmit = transmit

    def command(self, cla, ins, p1, p2, data=b""):
        # Extended length throughout: signatures and certificates need it.
        head = bytes([cla, ins, p1, p2, 0])
        lc = len(data).to_bytes(2, "big") + data if data else b""
        out, sw = self._transmit(head + lc + b"\0\0")
        if sw != 0x9000:
            raise SystemExit(f"device refused INS {ins:02X} P1 {p1:02X}: {sw:04X}")
        return out

    def login(self, security_officer=False):
        who = "SO-PIN" if security_officer else "User PIN"
        pin = getpass.getpass(f"{who}: ")
        pin = so_pin(pin) if security_officer else pin.encode()
        self.command(0x00, 0x20, 0x00, 0x88 if security_officer else 0x81, pin)

    def generate(self, key):
        r = self.command(0x00, 0x46, key, 0, bytes.fromhex("5F2901D5"))
        return r[-PK_LEN:]

    def public_key(self, key):
        return self.command(0x80, 0x54, 0x60, key)

    def sign(self, key, pk, message):
        if len(message) <= MAX_MESSAGE:
            sig = self.command(0x80, 0x68, key, 0xD5, message)
        else:
            sig = self.command(0x80, 0x68, key, 0xD6, external_mu(pk, message))
        assert len(sig) == SIG_LEN
        return sig


def health(answer):
    """STORE HEALTH of a board with three-copy storage: (report, all well)."""
    if len(answer) != 20 or answer[0] != 1:
        raise SystemExit("unknown health report")
    n = [int.from_bytes(answer[i:i + 2], "big") for i in range(2, 16, 2)]
    lines = [f"memory chip {c}: {'in use' if answer[1] >> i & 1 else 'NOT WORKING'}"
             for i, c in enumerate("AB")]
    names = ("internal flash", "chip A", "chip B", "PIN counter log", "SO-PIN and epoch block")
    lines += [f"repaired since power-up, {what}: {k}" for what, k in zip(names, n)]
    lines += [f"damaged beyond repair: {n[5]}", f"failed chip writes: {n[6]}",
              f"repairs over the device's life: {int.from_bytes(answer[16:], 'big')}"]
    return "\n".join(lines), answer[1] == 3 and n[5] == 0 and n[6] == 0


def connect():
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from pico2hsm.device import Pico2HSM
    dev = Pico2HSM()
    dev.connect()
    dev.select_applet()
    return Hsm(dev.transmit)


def write(path, data, secret=False):
    # Never overwrite: a share or a backup can be the only copy.
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600 if secret else 0o644)
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    print(f"wrote {path}")


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def cmd(name, *args, key=True):
        p = sub.add_parser(name)
        if key:
            p.add_argument("--key", type=int, required=True, help="key reference, 1 to 251")
        for flags, kw in args:
            p.add_argument(flags, **kw)
    out = ("--out", {"required": True})
    cmd("keygen", ("--pub", {"required": True}))
    cmd("root", ("--cn", {"required": True}), ("--days", {"type": int, "default": 3650}), out)
    cmd("issue", ("--ca", {"required": True}), ("--csr", {"required": True}),
        ("--days", {"type": int, "default": 90}), out)
    cmd("backup", out)
    cmd("import", ("file", {}))
    cmd("split", ("--threshold", {"type": int, "default": 2}),
        ("--shares", {"type": int, "default": 3}), ("--out-prefix", {"default": "share"}), key=False)
    cmd("restore", ("files", {"nargs": "+"}), key=False)
    p = sub.add_parser("health", help="state of the three key store copies (no PIN)")
    p.add_argument("--check", action="store_true", help="check and repair every copy first")
    a = ap.parse_args()

    pem = serialization.Encoding.PEM
    hsm = connect()
    if a.cmd == "health":
        text, good = health(hsm.command(0x80, 0x54, 0x48, int(a.check)))
        print(text)
        if not good:
            raise SystemExit("needs attention: make a backup now")
        return
    hsm.login(a.cmd in ("split", "restore"))
    if a.cmd == "keygen":
        key = serialization.load_der_public_key(spki(hsm.generate(a.key)))
        write(a.pub, key.public_bytes(pem, serialization.PublicFormat.SubjectPublicKeyInfo))
    elif a.cmd == "root":
        write(a.out, root(hsm, a.key, a.cn, a.days).public_bytes(pem))
    elif a.cmd == "issue":
        ca = x509.load_pem_x509_certificate(open(a.ca, "rb").read())
        csr = x509.load_pem_x509_csr(open(a.csr, "rb").read())
        write(a.out, issue(hsm, a.key, ca, csr, a.days).public_bytes(pem))
    elif a.cmd == "backup":
        write(a.out, hsm.command(0x80, 0x72, a.key, 0x92))
    elif a.cmd == "import":
        hsm.command(0x80, 0x74, a.key, 0x93, open(a.file, "rb").read())
        print("imported")
    elif a.cmd == "split":
        paths = [f"{a.out_prefix}{x}.bin" for x in range(1, a.shares + 1)]
        if any(os.path.exists(p) for p in paths):
            raise SystemExit("share files with these names exist already")
        hsm.command(0x80, 0x54, 0x61, 0, bytes([a.threshold, a.shares]))
        for x, p in enumerate(paths, 1):
            write(p, hsm.command(0x80, 0x54, 0x62, x), secret=True)
        print(f"DKEK set; any {a.threshold} of the {a.shares} files restore it")
    elif a.cmd == "restore":
        missing = None
        for f in a.files:
            missing = hsm.command(0x80, 0x54, 0x63, 0, open(f, "rb").read())[0]
        print("DKEK restored" if missing == 0 else f"{missing} more share(s) needed")


if __name__ == "__main__":
    main()
