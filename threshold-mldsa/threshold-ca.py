#!/usr/bin/env python3
"""Certificates from a CA key that several people hold together (ML-DSA-65).

  threshold-ca.py root  --cn "Lab Root" --out root.pem            KEY
  threshold-ca.py csr   --cn "Lab Issuing CA" --out issuing.csr   KEY
  threshold-ca.py intermediate --ca root.pem --csr x.csr --out x.pem  KEY
  threshold-ca.py issue --ca root.pem --csr leaf.csr --out leaf.pem   KEY
  threshold-ca.py crl   --ca root.pem --revoke leaf.pem --out ca.crl  KEY
  threshold-ca.py show  leaf.pem.tbs

KEY is  --key KEYFILE --gid KEYNAME --signers 1,3 SOCKET SOCKET

Each command writes the exact bytes to be signed to OUT.tbs and waits.  Every
signer looks at that file with `show` on their own computer, approves it with
`tmldsa approve`, and then you press Enter.  The coordinator could lie about
what it is asking for, so a holder must read the file itself, never a
description of it.

The certificate code is mldsa-ca.py, the same as for a single board.
Needs `cryptography` 47 or later.
"""
import argparse
import hashlib
import importlib.util
import os
import pathlib
import subprocess
import tempfile

from cryptography import x509
from cryptography.hazmat.primitives import serialization

HERE = pathlib.Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("mldsa_ca", HERE.parent / "mldsa-firmware/mldsa-ca.py")
one = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(one)

TMLDSA = os.environ.get("TMLDSA", str(HERE / "target/release/tmldsa"))


class Holders:
    """Stands where mldsa-ca.py expects a device."""

    def __init__(self, a):
        self.a = a
        self.known = ["--key", a.key, "--gid", a.gid]

    def public_key(self, _key):
        with tempfile.TemporaryDirectory() as d:
            raw = pathlib.Path(d, "raw")
            subprocess.run([TMLDSA, "public", *self.known, "--raw", raw], check=True, stdout=subprocess.DEVNULL)
            pk = raw.read_bytes()
        if len(pk) != one.PK_LEN:
            raise SystemExit("certificates need an ML-DSA-65 key")
        return pk

    def sign(self, _key, _pk, tbs):
        a, path = self.a, self.a.out + ".tbs"
        pathlib.Path(path).write_bytes(tbs)
        print(f"to sign: {path}, SHA-256 {hashlib.sha256(tbs).hexdigest()}\n"
              f"each signer: threshold-ca.py show {path}\n"
              f"             tmldsa approve --dir THEIR-FOLDER --signers {a.signers} {path}")
        input("press Enter when all of them have approved it ")
        with tempfile.TemporaryDirectory() as d:
            sig = pathlib.Path(d, "sig")
            if subprocess.run([TMLDSA, "sign", *self.known, "--out", sig, path, *a.sockets]).returncode:
                raise SystemExit("not signed")
            return sig.read_bytes()


def show(tbs):
    """The certificate, request or revocation list that a signature on these bytes would make."""
    whole = one.der(0x30, tbs, one.ALG, one.der(0x03, b"\0" + bytes(one.SIG_LEN)))
    lines = [f"SHA-256 {hashlib.sha256(tbs).hexdigest()}"]
    for kind, load in (("certificate", x509.load_der_x509_certificate), ("request", x509.load_der_x509_csr),
                       ("revocation list", x509.load_der_x509_crl)):
        try:
            x = load(whole)
            # Extensions and dates decode late, so a damaged file fails here and not half-way through.
            extensions = list(x.extensions)
            break
        except ValueError:
            continue
    else:
        raise SystemExit("this is not a certificate, a request or a revocation list: don't approve it unread")
    lines.append(f"a {kind}")
    if kind != "request":
        lines.append(f"issuer: {x.issuer.rfc4514_string()}")
    if kind != "revocation list":
        info = x.public_key().public_bytes(serialization.Encoding.DER,
                                           serialization.PublicFormat.SubjectPublicKeyInfo)
        lines += [f"subject: {x.subject.rfc4514_string() or '(none)'}",
                  f"its public key: SHA-256 {hashlib.sha256(info).hexdigest()}"]
    if kind == "certificate":
        lines += [f"serial number: {x.serial_number:x}",
                  f"valid: {x.not_valid_before_utc:%Y-%m-%d %H:%M} to {x.not_valid_after_utc:%Y-%m-%d %H:%M} UTC"]
    if kind == "revocation list":
        lines += [f"issued: {x.last_update_utc:%Y-%m-%d %H:%M} UTC, next by {x.next_update_utc:%Y-%m-%d}",
                  *(f"revokes {r.serial_number:x}" for r in x)]
    for e in extensions:
        lines.append(f"{'critical ' if e.critical else ''}{e.oid._name}: {e.value}")
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def cmd(name, *args):
        p = sub.add_parser(name)
        for flag, kw in args:
            p.add_argument(flag, **kw)
        for flag in ("--key", "--gid", "--signers", "--out"):
            p.add_argument(flag, required=True)
        p.add_argument("sockets", nargs="+")
    needed = {"required": True}
    days = lambda n: ("--days", {"type": int, "default": n})
    cmd("root", ("--cn", needed), days(3650), ("--path-len", {"type": int}))
    cmd("csr", ("--cn", needed))
    cmd("intermediate", ("--ca", needed), ("--csr", needed), days(1825), ("--path-len", {"type": int, "default": 0}))
    cmd("issue", ("--ca", needed), ("--csr", needed), days(90))
    cmd("crl", ("--ca", needed), ("--revoke", {"action": "append", "default": []}), ("--previous", {}), days(30))
    sub.add_parser("show").add_argument("file")
    a = ap.parse_args()
    read = lambda path: pathlib.Path(path).read_bytes()
    if a.cmd == "show":
        print(show(read(a.file)))
        return
    hsm = Holders(a)
    if a.cmd == "root":
        made = one.root(hsm, 0, a.cn, a.days, a.path_len)
    elif a.cmd == "csr":
        made = one.request(hsm, 0, a.cn)
    elif a.cmd == "crl":
        previous = x509.load_pem_x509_crl(read(a.previous)) if a.previous else None
        made = one.revocation_list(hsm, 0, x509.load_pem_x509_certificate(read(a.ca)),
                                   [x509.load_pem_x509_certificate(read(f)) for f in a.revoke], a.days, previous)
    else:
        as_ca = a.cmd == "intermediate"
        made = one.issue(hsm, 0, x509.load_pem_x509_certificate(read(a.ca)), x509.load_pem_x509_csr(read(a.csr)),
                         a.days, as_ca, a.path_len if as_ca else None)
    one.write(a.out, made.public_bytes(serialization.Encoding.PEM))


if __name__ == "__main__":
    main()
