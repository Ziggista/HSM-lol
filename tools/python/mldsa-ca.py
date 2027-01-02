#!/usr/bin/env python3
"""Post-quantum certificates, keys and DKEK shares with a pico2hsm (feature `mldsa`).

  mldsa-ca.py keygen  --key 1 --pub ca.pub
  mldsa-ca.py root    --key 1 --cn "Lab Root" --days 3650 --out root.pem
  mldsa-ca.py keygen  --key 3 --pub chip.pub --in-chip    (ball version: made in the W72)
  mldsa-ca.py csr     --key 2 --cn "Lab Issuing CA" --out issuing.csr
  mldsa-ca.py intermediate --key 1 --ca root.pem --csr issuing.csr --out issuing.pem \\
              --crl-url http://pki.lab/root.crl --issuer-url http://pki.lab/root.cer
  mldsa-ca.py issue   --key 2 --ca issuing.pem --csr leaf.csr --days 90 --out leaf.pem \\
              --crl-url http://pki.lab/issuing.crl --issuer-url http://pki.lab/issuing.cer --purpose server
  mldsa-ca.py crl     --key 2 --ca issuing.pem --revoke leaf.pem --out issuing.crl
  mldsa-ca.py keygen  --key 4 --pub kem.pub --algorithm ml-kem-1024
  mldsa-ca.py issue   --key 2 --ca issuing.pem --public-key kem.pub --cn "Lab Files" --out kem.pem
  mldsa-ca.py decapsulate --key 4 --ciphertext ct.bin --out secret.bin
  mldsa-ca.py holder-key --name alice                      (each holder, on their own computer)
  mldsa-ca.py split   --threshold 2 --holder alice.pub --holder bob.pub --holder carol.pub
  mldsa-ca.py check   --key alice.key --share share-alice.sealed --backup key1.wrapped
  mldsa-ca.py restore --board-key board.pub
  mldsa-ca.py reseal  --key alice.key --share share-alice.sealed --to board.pub --out for-board.sealed
  mldsa-ca.py backup  --key 1 --out key1.wrapped
  mldsa-ca.py import  --key 1 key1.wrapped
  mldsa-ca.py verify  share1.bin share3.bin --backup key1.wrapped
  mldsa-ca.py text    alice.pub                          (to paste into the box's SERIAL port)
  mldsa-ca.py health  --check
  mldsa-ca.py set-up                                     (a new box, or one to be wiped: its PINs)
  mldsa-ca.py new-user-pin                               (after the SO-PIN: a blocked or forgotten one)
  mldsa-ca.py change-pin
  mldsa-ca.py pins-from pc                               ("Large": let the computer send PINs too)
  mldsa-ca.py status
  mldsa-ca.py modules --want rsa+piv                     (before an update: would keys go out of reach?)
  mldsa-ca.py signing-chip
  mldsa-ca.py touch   --key 1 off
  mldsa-ca.py update-mode
  mldsa-ca.py boot-keys
  mldsa-ca.py retire-boot-key 0
  mldsa-ca.py boards                                     (the boards plugged in, with serial numbers)
  mldsa-ca.py --serial E66141040396962A status           (or HSM_SERIAL=...: this board and no other)

New keys are ML-DSA-87 unless --algorithm says otherwise, and always in the W72
signing chip.  Keys that exist go on working, whichever they are.

Keys in the W72 are for issuing CAs: they have no backup, so `root` refuses
them.  With DIP switch 7 on, the user PIN is the W72's own, which opens its keys
and no others; `new-user-pin` then sets that one.

An ML-KEM key opens what others encrypt for it: `decapsulate` gives the 32
bytes that both sides then use as a key.  It can't sign, so it can't ask for a
certificate by itself: `issue --public-key` takes your word for whose it is.

--crl-url and --issuer-url belong to the CA that signs: they are where a program
finds that CA's revocation list and certificate.  They can't be added later, and
this tool does not publish the files.

PINs are asked for, never taken from the command line.  A box with keys
("Large") asks for them itself: they are typed there and never reach the
computer.  It types 0 to 9 and A to F.

Shares.  The device encrypts each share for its holder, so the computer that
runs `split` never sees one it can use.  To restore, the new board makes a key
of its own (`restore` writes it to a file and waits); each holder encrypts
their share for that key with `reseal`.  What this rests on is that every key
is the right person's, or the right board's: compare its fingerprint by phone
or in person, not through the computer or mail that carried the file.

The box's two-letter commands (docs/SERIAL_CLI.md) show the same keys, shares
and backups as text.  Every command here takes such text, saved from the
terminal, in place of its file, and `text` makes it from a file.

`split --shares 3` without holders, `restore FILE...` and `verify` use shares
in clear, for tests: whoever has T of the files can open every backup.  The
approved-only firmware refuses to give out or take such shares.

Several boards.  With more than one plugged in, the tool does nothing until
told which: --serial, or HSM_SERIAL in the environment, with the number that
`boards` shows.  It is the board's USB serial number, which Linux and macOS
put in the reader's name.  Windows doesn't, so there the tool asks each board
itself.  A board that shows none is in use by another program or has older
firmware; --reader NAME takes that one.

A board with an APPROVE button waits for one press for every signature,
decapsulation, backup and split.

Needs `cryptography` 47 or later (ML-DSA) and `pyscard`.
"""
import argparse
import base64
import datetime as dt
import getpass
import hashlib
import pathlib
import os
import re
import sys
import typing

from cryptography import x509
from cryptography.hazmat.primitives import hashes, keywrap, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

class Algorithm(typing.NamedTuple):
    name: str
    id: int            # the device's (firmware/src/security/pq.rs); the next one is for a hash
    public: int        # bytes; every algorithm has a length of its own
    output: int        # of the signature or the ciphertext
    arc: int           # last bytes of its object identifier
    signs: bool

    @property
    def der(self):     # RFC 9881 and 9935: no parameters
        return bytes.fromhex("300b0609608648016503") + self.arc.to_bytes(3, "big")


ALGORITHMS = {a.name.lower(): a for a in (
    Algorithm("ML-DSA-87", 0xD8, 2592, 4627, 0x040313, True),
    Algorithm("ML-DSA-65", 0xD5, 1952, 3309, 0x040312, True),
    Algorithm("ML-KEM-1024", 0xDB, 1568, 1568, 0x040403, False),
    Algorithm("ML-KEM-768", 0xDA, 1184, 1088, 0x040402, False))}
DEFAULT, IN_CHIP = "ml-dsa-87", 0xDC
# Largest message one command can carry; longer ones go as µ.
MAX_MESSAGE = 4000


def algorithm(public):
    """What a device's raw public key is for."""
    for a in ALGORITHMS.values():
        if a.public == len(public):
            return a
    raise SystemExit("a public key of an unknown kind: get a newer version of this tool")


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


def spki(pk):
    return der(0x30, algorithm(pk).der, der(0x03, b"\0" + pk))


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


def for_encryption(public_key_info):
    return any(a.der in public_key_info[:24] for a in ALGORITHMS.values() if not a.signs)


PURPOSES = {"server": x509.ExtendedKeyUsageOID.SERVER_AUTH,
            "client": x509.ExtendedKeyUsageOID.CLIENT_AUTH,
            "code": x509.ExtendedKeyUsageOID.CODE_SIGNING,
            "email": x509.ExtendedKeyUsageOID.EMAIL_PROTECTION,
            "timestamp": x509.ExtendedKeyUsageOID.TIME_STAMPING,
            "ocsp": x509.ExtendedKeyUsageOID.OCSP_SIGNING}


def address(url):
    """An address for a certificate.  Plain http: RFC 5280 section 8 warns that
    https can need the very certificate that is being checked."""
    if not (url.isascii() and url.startswith(("http://", "ldap://")) and url.isprintable()) \
            or " " in url or not url.split("://", 1)[1].strip("/"):
        raise SystemExit(f"{url!r}: give an http:// or ldap:// address")
    return x509.UniformResourceIdentifier(url)


def extras(crl_urls=(), issuer_urls=(), purposes=(), as_ca=False):
    """Where to find the CA's CRL and certificate, and what the key is for.
    In a CA's certificate the purposes are a limit on what is below it."""
    out = []
    if purposes:
        # RFC 3161 2.3: critical, and alone, for a time-stamping key.
        stamp = "timestamp" in purposes and not as_ca
        if stamp and len(set(purposes)) > 1:
            raise SystemExit("a time-stamping certificate can have no other purpose")
        oids = [PURPOSES[p] for p in dict.fromkeys(purposes)]
        out.append((x509.ExtendedKeyUsage(oids), stamp))
    if "ocsp" in purposes and not as_ca:
        # RFC 6960 4.2.2.2.1: without it, clients ask whether this one is revoked.
        out.append((x509.OCSPNoCheck(), False))
    if crl_urls:
        # One point with several addresses: they are the same CRL.
        out.append((x509.CRLDistributionPoints([x509.DistributionPoint(
            [address(u) for u in crl_urls], None, None, None)]), False))
    if issuer_urls:
        out.append((x509.AuthorityInformationAccess([x509.AccessDescription(
            x509.AuthorityInformationAccessOID.CA_ISSUERS, address(u)) for u in issuer_urls]), False))
    return out


def certificate(alg, sign, issuer, subject, public_key_info, days, issuer_key_id, ca, path_len=None,
                names=None, more=()):
    """A v3 certificate; `sign(tbs)` returns the signature of kind `alg`."""
    now = now_utc()
    usage = dict.fromkeys(("digital_signature", "content_commitment", "key_encipherment",
                           "data_encipherment", "key_agreement", "key_cert_sign", "crl_sign",
                           "encipher_only", "decipher_only"), False)
    usage.update({"key_cert_sign": True, "crl_sign": True} if ca
                 else {"key_encipherment": True} if for_encryption(public_key_info)   # RFC 9935
                 else {"digital_signature": True})
    exts = [
        extension(x509.BasicConstraints(ca=ca, path_length=path_len), True),
        extension(x509.KeyUsage(**usage), True),
        extension(x509.SubjectKeyIdentifier(key_id(public_key_info)), False),
        extension(x509.AuthorityKeyIdentifier(issuer_key_id, None, None), False),
    ]
    if names is not None:
        # RFC 5280 4.2.1.6: critical when there is no subject name.
        exts.append(extension(names, not list(subject)))
    exts += [extension(value, critical) for value, critical in more]
    tbs = der(0x30,
              der(0xA0, integer(2)),
              integer(int.from_bytes(os.urandom(16), "big") >> 1 | 1),
              alg,
              issuer.public_bytes(),
              der(0x30, when(now), when(now + dt.timedelta(days=days))),
              subject.public_bytes(),
              public_key_info,
              der(0xA3, der(0x30, *exts)))
    return x509.load_der_x509_certificate(der(0x30, tbs, alg, der(0x03, b"\0" + sign(tbs))))


def now_utc():
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0)


def external_mu(pk, message):
    """FIPS 204 µ for pure ML-DSA with an empty context."""
    tr = hashlib.shake_256(pk).digest(64)
    return hashlib.shake_256(tr + b"\0\0" + message).digest(64)


def root(hsm, key, cn, days, path_len=None):
    pk = hsm.public_key(key)
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, cn)])
    info = spki(pk)
    return certificate(algorithm(pk).der, lambda m: hsm.sign(key, pk, m), name, name, info, days, key_id(info), True,
                       path_len)


def request(hsm, key, cn):
    """A PKCS#10 request for a key on the device."""
    pk = hsm.public_key(key)
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, cn)])
    info = der(0x30, integer(0), name.public_bytes(), spki(pk), der(0xA0))
    csr = der(0x30, info, algorithm(pk).der, der(0x03, b"\0" + hsm.sign(key, pk, info)))
    return x509.load_der_x509_csr(csr)


def signer(hsm, key, ca, crl=False):
    """Check that `ca` may sign with this key: (public key, its key id)."""
    pk = hsm.public_key(key)
    info = ca.public_key().public_bytes(serialization.Encoding.DER,
                                        serialization.PublicFormat.SubjectPublicKeyInfo)
    if info != spki(pk):
        raise SystemExit("the CA certificate is not for this key")
    usage = ca.extensions.get_extension_for_class(x509.KeyUsage).value
    if not ca.extensions.get_extension_for_class(x509.BasicConstraints).value.ca \
            or not (usage.crl_sign if crl else usage.key_cert_sign):
        raise SystemExit("that certificate is not a CA's")
    return pk, key_id(info)


class Unproven(typing.NamedTuple):
    """In place of a request, for a key that can't sign one (ML-KEM)."""
    subject: x509.Name
    key: object
    extensions: x509.Extensions = x509.Extensions([])

    def public_key(self):
        return self.key


def unproven(pem, cn):
    key = serialization.load_pem_public_key(pem)
    if not for_encryption(key.public_bytes(serialization.Encoding.DER,
                                           serialization.PublicFormat.SubjectPublicKeyInfo)):
        raise SystemExit("--public-key is for ML-KEM keys; one that signs makes a CSR")
    return Unproven(x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, cn)]), key)


def issue(hsm, key, ca, csr, days, as_ca=False, path_len=None, more=()):
    """A certificate for `csr`: a leaf, or an intermediate CA.  `more`: see `extras`."""
    if not isinstance(csr, Unproven) and not csr.is_signature_valid:
        raise SystemExit("the CSR's signature is not valid")
    pk, issuer_id = signer(hsm, key, ca)
    if now_utc() + dt.timedelta(days=days) > ca.not_valid_after_utc:
        raise SystemExit(f"--days goes past the CA's own end, {ca.not_valid_after_utc:%Y-%m-%d}")
    limit = ca.extensions.get_extension_for_class(x509.BasicConstraints).value.path_length
    if as_ca and limit is not None and (path_len is None or path_len >= limit):
        raise SystemExit(f"this CA allows {limit} level(s) of CAs below it; use a smaller --path-len")
    # Clients take a CA's own purposes as a limit on everything below it.
    try:
        allowed = set(ca.extensions.get_extension_for_class(x509.ExtendedKeyUsage).value)
    except x509.ExtensionNotFound:
        allowed = {x509.ExtendedKeyUsageOID.ANY_EXTENDED_KEY_USAGE}
    if x509.ExtendedKeyUsageOID.ANY_EXTENDED_KEY_USAGE not in allowed:
        wanted = {o for v, _ in more if isinstance(v, x509.ExtendedKeyUsage) for o in v}
        if not wanted or not wanted <= allowed:
            raise SystemExit("this CA is limited to some purposes; give --purpose with one of those")
    # Only the names are copied from the request; every other extension is ours.
    try:
        names = csr.extensions.get_extension_for_class(x509.SubjectAlternativeName).value
    except x509.ExtensionNotFound:
        names = None
    if names is None and not list(csr.subject):
        raise SystemExit("the CSR has no name at all")
    info = csr.public_key().public_bytes(serialization.Encoding.DER,
                                         serialization.PublicFormat.SubjectPublicKeyInfo)
    return certificate(algorithm(pk).der, lambda m: hsm.sign(key, pk, m), ca.subject, csr.subject, info, days,
                       issuer_id, as_ca, path_len, names, more)


def revocation_list(hsm, key, ca, certs, days, previous=None):
    """A v2 CRL: the entries of `previous`, plus `certs`."""
    pk, issuer_id = signer(hsm, key, ca, crl=True)
    now, number, entries = now_utc(), 1, {}
    if previous is not None:
        if previous.issuer != ca.subject or not previous.is_signature_valid(ca.public_key()):
            raise SystemExit("the previous CRL is not from this CA")
        number += previous.extensions.get_extension_for_class(x509.CRLNumber).value.crl_number
        entries = {r.serial_number: r.revocation_date_utc for r in previous}
    for c in certs:
        try:
            c.verify_directly_issued_by(ca)
        except Exception:
            raise SystemExit(f"certificate {c.serial_number:x} is not from this CA") from None
        entries.setdefault(c.serial_number, now)
    listed = [der(0x30, integer(n), when(t)) for n, t in sorted(entries.items())]
    exts = [extension(x509.AuthorityKeyIdentifier(issuer_id, None, None), False),
            extension(x509.CRLNumber(number), False)]
    tbs = der(0x30, integer(1), algorithm(pk).der, ca.subject.public_bytes(),
              when(now), when(now + dt.timedelta(days=days)),
              der(0x30, *listed) if listed else b"",
              der(0xA0, der(0x30, *exts)))
    return x509.load_der_x509_crl(der(0x30, tbs, algorithm(pk).der,
                                      der(0x03, b"\0" + hsm.sign(key, pk, tbs))))


# --- Shares and backups, without a device ----------------------------------

def gf_mul(a, b):
    p = 0
    for _ in range(8):
        p ^= a * (b & 1)
        a = (a << 1) ^ (0x11B if a & 0x80 else 0)
        b >>= 1
    return p


def read_share(data):
    """(set id, T, N, x, y, KCV) of a share (layout: pqc/src/shamir.rs)."""
    if len(data) != 56 or data[:5] != b"P2KS\x01" \
            or hashlib.sha256(data[:52]).digest()[:4] != data[52:]:
        raise SystemExit("not a share, or a damaged one")
    return data[5:9], data[9], data[10], data[11], data[12:44], data[44:52]


def combine(shares):
    """The DKEK from T or more shares; every one given is checked."""
    parsed = [read_share(s) for s in shares]
    if len({(p[0], p[1], p[2], p[5]) for p in parsed}) != 1:
        raise SystemExit("these shares are from different splits")
    threshold = parsed[0][1]
    points = {p[3]: p[4] for p in parsed}
    if len(points) != len(parsed):
        raise SystemExit("the same share was given twice")
    if len(points) < threshold:
        raise SystemExit(f"each share is intact, but {threshold} are needed to check them together")

    def at(x0, xs):
        out = bytearray(32)
        for i in xs:
            c = 1
            for j in xs:
                if j != i:
                    # (x0 - xj) / (xi - xj); a^254 is 1/a.
                    d, inverse = i ^ j, 1
                    for _ in range(254):
                        inverse = gf_mul(inverse, d)
                    c = gf_mul(c, gf_mul(x0 ^ j, inverse))
            for k in range(32):
                out[k] ^= gf_mul(c, points[i][k])
        return bytes(out)
    base = sorted(points)[:threshold]
    dkek = at(0, base)
    if hashlib.sha256(dkek).digest()[:8] != parsed[0][5]:
        raise SystemExit("the shares do NOT give the key they were made from")
    for x in points:
        if at(x, base) != points[x]:
            raise SystemExit(f"share {x} does not belong to the others")
    return dkek


# --- Shares encrypted for a holder or a board (security/share_box.rs) -------

class Version(typing.NamedTuple):
    number: int
    curve: object
    field: int         # bytes of a coordinate, and of the private key
    kem: Algorithm
    hash: object
    label: bytes

    @property
    def point(self):
        return 1 + 2 * self.field

    @property
    def public(self):
        return self.point + self.kem.public

    @property
    def sealed(self):
        return 5 + self.point + self.kem.output + 64


# 2 is for new keys; holders may still have keys of version 1.
VERSIONS = {v.number: v for v in (
    Version(1, ec.SECP256R1(), 32, ALGORITHMS["ml-kem-768"], hashes.SHA256, b"pico2hsm share"),
    Version(2, ec.SECP384R1(), 48, ALGORITHMS["ml-kem-1024"], hashes.SHA384, b"pico2hsm share 2"))}
KEM_SEED = 64
KEY_FILE = b"P2HK\x01"
# What these files are called where they are text: on the box's SERIAL port
# (docs/SERIAL_CLI.md).
BLOCKS = re.compile(rb"-----BEGIN (HSM SHARE KEY|HSM SHARE|HSM KEY BACKUP)-----(.*?)-----END \1-----", re.S)


def read_file(path):
    """A file, or the one block of ours in it if it is a terminal's text."""
    data = pathlib.Path(path).read_bytes()
    found = BLOCKS.findall(data)
    if len(found) > 1:
        raise SystemExit(f"{path}: more than one block in it. Keep only the one you mean")
    if not found:
        return data
    try:
        return base64.b64decode(b"".join(found[0][1].split()), validate=True)
    except ValueError:
        raise SystemExit(f"{path}: the block in it is damaged") from None


def as_text(data):
    """A key for shares, an encrypted share or a backup, to paste into the
    box's serial port."""
    if len(data) in [v.public for v in VERSIONS.values()]:
        read_public(data)
        label = "HSM SHARE KEY"
    elif data[:4] == b"P2KE":
        label = "HSM SHARE"
    elif data[:4] in (b"P2KS", KEY_FILE[:4]):
        raise SystemExit("this is a secret. It never goes over that port")
    elif len(data) >= 58 and data[8] in [a.id for a in ALGORITHMS.values()]:
        label = "HSM KEY BACKUP"
    else:
        raise SystemExit("neither a key for shares, an encrypted share, nor a backup of an ML-DSA or ML-KEM key")
    b = base64.b64encode(data).decode()
    return "\n".join([f"-----BEGIN {label}-----", *(b[i:i + 64] for i in range(0, len(b), 64)), f"-----END {label}-----"])
ROUNDS = 600_000


def fingerprint(public):
    h = hashlib.sha256(public).hexdigest()[:32]
    return " ".join(h[i:i + 4] for i in range(0, 32, 4))


def kem_classes(version):
    from cryptography.hazmat.primitives.asymmetric import mlkem
    return ((mlkem.MLKEM768PrivateKey, mlkem.MLKEM768PublicKey) if version.number == 1
            else (mlkem.MLKEM1024PrivateKey, mlkem.MLKEM1024PublicKey))


def read_public(data):
    try:
        v, = (v for v in VERSIONS.values() if v.public == len(data))
        return (v, ec.EllipticCurvePublicKey.from_encoded_point(v.curve, data[:v.point]),
                kem_classes(v)[1].from_public_bytes(data[v.point:]))
    except ValueError:
        raise SystemExit("not a key for shares, or a damaged one") from None


POINT = (serialization.Encoding.X962, serialization.PublicFormat.UncompressedPoint)


class ShareKey:
    """A holder's private key: P-384 scalar (48) and ML-KEM-1024 seed (64), or
    in version 1 P-256 (32) and ML-KEM-768 (64)."""

    def __init__(self, raw=None, version=2):
        if raw:
            version, = (v.number for v in VERSIONS.values() if v.field + KEM_SEED == len(raw))
        self.version = v = VERSIONS[version]
        self.ec = (ec.derive_private_key(int.from_bytes(raw[:v.field], "big"), v.curve) if raw
                   else ec.generate_private_key(v.curve))
        self.kem = kem_classes(v)[0].from_seed_bytes(raw[v.field:] if raw else os.urandom(KEM_SEED))
        self.public = (self.ec.public_key().public_bytes(*POINT)
                       + self.kem.public_key().public_bytes_raw())

    def raw(self):
        return (self.ec.private_numbers().private_value.to_bytes(self.version.field, "big")
                + self.kem.private_bytes_raw())

    def open(self, sealed):
        v = self.version
        if sealed[:4] != b"P2KE" or len(sealed) not in [x.sealed for x in VERSIONS.values()]:
            raise SystemExit("not an encrypted share")
        clear, wrapped = sealed[:-64], sealed[-64:]
        try:
            if len(sealed) != v.sealed or sealed[4] != v.number:
                raise ValueError
            once = ec.EllipticCurvePublicKey.from_encoded_point(v.curve, clear[5:5 + v.point])
            z = self.ec.exchange(ec.ECDH(), once) + self.kem.decapsulate(clear[5 + v.point:])
            return keywrap.aes_key_unwrap_with_padding(share_wrap_key(v, z, self.public, clear), wrapped)
        except (ValueError, keywrap.InvalidUnwrap):
            raise SystemExit("this share is for another key, or damaged") from None


def share_wrap_key(v, z, recipient, clear):
    salt = hashlib.new(v.hash.name, recipient + clear).digest()
    return HKDF(v.hash(), 32, salt, v.label).derive(z)


def seal(share, recipient):
    v, to_ec, to_kem = read_public(recipient)
    once = ec.generate_private_key(v.curve)
    kem, ct = to_kem.encapsulate()
    clear = b"P2KE" + bytes([v.number]) + once.public_key().public_bytes(*POINT) + ct
    key = share_wrap_key(v, once.exchange(ec.ECDH(), to_ec) + kem, recipient, clear)
    return clear + keywrap.aes_key_wrap_with_padding(key, share)


def lock_key(key, passphrase):
    """The key file: magic, salt (16), and the key under the passphrase."""
    salt = os.urandom(16)
    k = hashlib.pbkdf2_hmac("sha256", passphrase.encode(), salt, ROUNDS)
    return KEY_FILE + salt + keywrap.aes_key_wrap_with_padding(k, key.raw())


def unlock_key(data, passphrase):
    if len(data) not in (5 + 16 + 104, 5 + 16 + 120) or data[:5] != KEY_FILE:
        raise SystemExit("not a holder's key file")
    k = hashlib.pbkdf2_hmac("sha256", passphrase.encode(), data[5:21], ROUNDS)
    try:
        return ShareKey(keywrap.aes_key_unwrap_with_padding(k, data[21:]))
    except keywrap.InvalidUnwrap:
        raise SystemExit("wrong passphrase, or a damaged key file") from None


def open_backup(dkek, blob):
    """The raw public key of a post-quantum backup, and its algorithm (layout:
    security/pq_blob.rs)."""
    from cryptography.hazmat.primitives.asymmetric import mldsa, mlkem
    kinds = {a.id: a for a in ALGORITHMS.values()}
    if len(blob) < 58 or blob[8] not in kinds or blob[9] != 2:
        raise SystemExit("not a backup of an ML-DSA or ML-KEM key")
    if blob[:8] != hashlib.sha256(dkek).digest()[:8]:
        raise SystemExit("this backup needs the shares of another split")
    kind = kinds[blob[8]]
    # ML-DSA-65 keeps the hash that its older backups have.
    digest = hashes.SHA256() if kind.name == "ML-DSA-65" else hashes.SHA384()
    key = HKDF(digest, 32, blob[10:42], f"pico2hsm {kind.name} key wrap".encode()).derive(dkek)
    try:
        plain = keywrap.aes_key_unwrap_with_padding(key, blob[42:])
    except keywrap.InvalidUnwrap:
        raise SystemExit("the backup is damaged") from None
    private = {"ML-DSA-65": mldsa.MLDSA65PrivateKey, "ML-DSA-87": mldsa.MLDSA87PrivateKey,
               "ML-KEM-768": mlkem.MLKEM768PrivateKey, "ML-KEM-1024": mlkem.MLKEM1024PrivateKey}
    seed = plain[:32 if kind.signs else KEM_SEED]
    return private[kind.name].from_seed_bytes(seed).public_key().public_bytes_raw(), kind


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


PIN_PAD_SAYS = {0x6401: "cancelled on the box; no PIN attempt was used up",
                0x6402: "the two new PINs differ; nothing was changed",
                0x6408: "nobody typed a PIN on the box in time (are its switches 1 to 3 on?)"}


def new_secret(what, check):
    """A new PIN, typed twice on this computer."""
    pin = check(getpass.getpass(f"New {what}: "))
    if pin != check(getpass.getpass(f"New {what} again: ")):
        raise SystemExit("they differ")
    return pin


def user_pin(text, keys_only=False):
    if not 6 <= len(text) <= 16:
        raise SystemExit("the user PIN has 6 to 16 characters")
    if keys_only and set(text) - set("0123456789ABCDEF"):
        raise SystemExit("the box has keys for 0 to 9 and A to F only: another PIN could never be typed there")
    return text.encode()


class Hsm:
    def __init__(self, transmit):
        self._transmit = transmit

    def command(self, cla, ins, p1, p2, data=b""):
        # Extended length throughout: signatures and certificates need it.
        head = bytes([cla, ins, p1, p2, 0])
        lc = len(data).to_bytes(2, "big") + data if data else b""
        out, sw = self._transmit(head + lc + b"\0\0")
        if sw == 0x6600:
            raise SystemExit("not approved: nobody pressed the button in time")
        if sw == 0x6F5F:
            raise SystemExit("the device failed its self-test and refuses everything; try `status`")
        if sw == 0x6983:
            raise SystemExit("this PIN is blocked: too many wrong attempts")
        if sw & 0xFFF0 == 0x63C0:
            raise SystemExit(f"wrong PIN, {sw & 15} attempts left")
        if sw == 0x6F10:
            raise SystemExit("no signing chip (W72) that works and is paired; try `signing-chip`")
        if sw in PIN_PAD_SAYS:
            raise SystemExit(PIN_PAD_SAYS[sw])
        if sw == 0x6982 and ins == 0x20:
            raise SystemExit("there is no such PIN yet: with switch 7 on it is the W72's, which `new-user-pin` sets")
        if sw == 0x6982:
            raise SystemExit("that needs another login.  On a board with a W72, switch 7 says whose PIN it is: "
                             "its keys need it on, all others off")
        if sw == 0x6400:
            raise SystemExit("the secure chip did not answer; no PIN attempt was used up by this")
        if sw != 0x9000:
            raise SystemExit(f"device refused INS {ins:02X} P1 {p1:02X}: {sw:04X}")
        return out

    def pin_entry(self):
        """Where it takes PINs from: "pc" (it has no keys), "box", or "either"."""
        out, sw = self._transmit(bytes([0x80, 0x5C, 1, 0, 0, 0, 0]))
        if sw != 0x9000 or out[:1] != b"\1":
            return "pc"
        return "either" if out[1] == 1 else "box"

    def on_the_box(self, what, cla, ins, p1, p2, more=b""):
        """A command whose PINs are typed on the box."""
        print(f"{what} on the box", file=sys.stderr)
        self.command(0x80, 0x5C, 0, 0, bytes([cla, ins, p1, p2]) + more)

    def set_up(self, tries=3, dkek_shares=None):
        tlv = lambda t, v: bytes([t, len(v)]) + v
        more = tlv(0x80, b"\0\1") + tlv(0x91, bytes([tries]))
        if dkek_shares is not None:
            more += tlv(0x92, bytes([dkek_shares]))
        entry = self.pin_entry()
        if entry == "box":
            self.on_the_box("type the SO-PIN and a new user PIN", 0x80, 0x50, 0, 0, more)
            return
        so = new_secret("SO-PIN (16 hex digits; for a second set-up the present one)", so_pin)
        user = new_secret("user PIN", lambda t: user_pin(t, entry == "either"))
        self.command(0x80, 0x50, 0, 0, more + tlv(0x82, so) + tlv(0x81, user))

    def new_user_pin(self):
        """After the security officer's login."""
        entry = self.pin_entry()
        if entry == "box":
            self.on_the_box("type the new user PIN", 0x00, 0x2C, 2, 0x81)
        else:
            self.command(0x00, 0x2C, 2, 0x81, new_secret("user PIN", lambda t: user_pin(t, entry == "either")))

    def change_pin(self, security_officer):
        ref = 0x88 if security_officer else 0x81
        entry, who = self.pin_entry(), "SO-PIN" if security_officer else "user PIN"
        if entry == "box":
            self.on_the_box(f"type the old and the new {who}", 0x00, 0x24, 1, ref)
            return
        check = so_pin if security_officer else lambda t: user_pin(t, entry == "either")
        # The old one may be from before the box had keys.
        old = so_pin(getpass.getpass(f"Old {who}: ")) if security_officer else getpass.getpass(f"Old {who}: ").encode()
        new = new_secret(who, check)
        self.command(0x00, 0x24, 1, ref, bytes([0x80, len(old)]) + old + bytes([0x81, len(new)]) + new)

    def take_pins_from(self, where):
        if self.pin_entry() == "pc":
            raise SystemExit("this box has no keys: its PINs always come from the computer")
        print("press APPROVE on the device", file=sys.stderr)
        self.command(0x80, 0x5C, 2, int(where == "pc"))

    def login(self, security_officer=False):
        who = "SO-PIN" if security_officer else "User PIN"
        entry, pin = self.pin_entry(), ""
        if entry != "box":
            pin = getpass.getpass(f"{who}: " if entry == "pc" else f"{who} (or only ENTER, to type it on the box): ")
        if entry != "pc" and not pin:
            self.on_the_box(f"type the {who}", 0x00, 0x20, 0x00, 0x88 if security_officer else 0x81)
            return
        pin = so_pin(pin) if security_officer else pin.encode()
        self.command(0x00, 0x20, 0x00, 0x88 if security_officer else 0x81, pin)

    def generate(self, key, kind, allow_hash=False, chip=False):
        """A new key; `chip`: made in the W72, which it never leaves."""
        policy = bytes([0x91, 2, kind.id, kind.id + 1]) if allow_hash else b""
        r = self.command(0x00, 0x46, key, 0,
                         bytes([0x5F, 0x29, 1, IN_CHIP if chip else kind.id]) + policy)
        return r[-kind.public:]

    def public_key(self, key):
        return self.command(0x80, 0x54, 0x60, key)

    def w72_pin(self):
        """(switch 7 on, a PIN is set, tries left, verified) and the keys in
        the W72; None for firmware without it."""
        out, sw = self._transmit(bytes([0x80, 0x54, 0x69, 2, 0, 0, 0]))
        return (tuple(out[:4]), list(out[4:])) if sw == 0x9000 and len(out) >= 4 else None

    def sign(self, key, pk, message):
        kind = algorithm(pk)
        if not kind.signs:
            raise SystemExit(f"key {key} is an {kind.name} key: it can't sign")
        print("press APPROVE on the device", file=sys.stderr)
        if len(message) <= MAX_MESSAGE:
            sig = self.command(0x80, 0x68, key, kind.id, message)
        else:
            try:
                sig = self.command(0x80, 0x68, key, kind.id + 1, external_mu(pk, message))
            except SystemExit as e:
                raise SystemExit(f"{e} (over {MAX_MESSAGE} bytes: needs a key made with "
                                 "--allow-hash)") from None
        assert len(sig) == kind.output
        return sig

    def decapsulate(self, key, ciphertext):
        kind = algorithm(self.public_key(key))
        if kind.signs:
            raise SystemExit(f"key {key} is an {kind.name} key: it only signs")
        if len(ciphertext) != kind.output:
            raise SystemExit(f"an {kind.name} ciphertext has {kind.output} bytes, this has {len(ciphertext)}")
        print("press APPROVE on the device", file=sys.stderr)
        return self.command(0x80, 0x62, key, kind.id, ciphertext)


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


TESTS = ("none", "SHA-2", "HMAC", "key derivation", "AES-GCM", "AES-CBC", "AES-CMAC", "AES-KWP",
         "random generator", "ECDSA", "ECDH", "ML-DSA", "RSA", "firmware image", "new key pair",
         "ML-KEM")


def self_test(answer):
    """SELF-TEST STATUS: (report, all well)."""
    if len(answer) < 5 or answer[0] != 1:
        raise SystemExit("unknown self-test report")
    _, passed, test, image, approved = answer[:5]
    failed = TESTS[test] if test < len(TESTS) else test
    lines = [f"self-tests: {'passed' if passed else f'FAILED ({failed})'}",
             f"firmware signature: {'good' if image == 1 else 'NONE OR BAD'}",
             f"approved mode: {'yes' if approved else 'no'}"]
    if len(answer) == 37:
        lines.append(f"firmware release key: {answer[5:].hex()}")
    return "\n".join(lines), passed == 1


def secure_chip(answer):
    """SECURE CHIP STATUS: (report, all well)."""
    if len(answer) not in (3, 9):   # 3: firmware before the chip's memory was reported
        raise SystemExit("unknown secure chip report")
    mode, kind, ours = answer[:3]
    text = ("NONE FOUND. PINs and keys rest on the main chip alone",
            "found, but not in use before the board is initialised again",
            "guards the PINs and keys",
            "NOT ANSWERING. This board's keys can't be opened without it")
    line = "secure chip: " + (text[mode] if mode < len(text) else f"unknown state {mode}")
    if kind:
        line += f" ({ {1: 'SE052F', 2: 'TPM 2.0', 3: 'MCX W72'}.get(kind, f'type {kind}')})"
    if mode == 2 and not ours:
        line += "\n  its link uses published keys: fine for a bench board only"
    if kind and len(answer) == 9:
        used, free = int.from_bytes(answer[3:5], "big"), int.from_bytes(answer[5:], "big")
        if free != 0xFFFFFFFF:
            line += f"\n  PINs set so far: {used}; the chip has {free} bytes left, and each new PIN uses some for good"
    return line, mode != 3


def signing_chip(answer):
    """W72 STATUS: (report, ready for keys)."""
    if len(answer) < 2:
        raise SystemExit("unknown signing chip report")
    state = answer[0]
    text = ("not paired yet", "paired", "its pairing can't be read", "its enclave does not work")
    return ("signing chip (W72): " + (text[state] if state < len(text) else f"unknown state {state}")
            + f"\n  life cycle: {answer[1:-2].hex()}, firmware {answer[-2]}.{answer[-1]}", state == 1)


def shared_test_key():
    f = pathlib.Path(__file__).parents[1] / "test-boot-key.sha256"
    return f.read_text().split()[0] if f.exists() else None


def boot_keys(answer):
    """BOOT KEYS: (report, fingerprints by slot)."""
    if len(answer) != 70 or answer[0] != 1:
        raise SystemExit("unknown boot key report")
    flags, valid, invalid, running, rollback = answer[1:6]
    prints = [answer[6 + 32 * i:38 + 32 * i].hex() for i in range(2)]
    lines = ["secure boot: " + ("on" if flags & 1 else "OFF: this board runs any firmware")]
    for i, f in enumerate(prints):
        state = ("retired" if invalid >> i & 1 else "in use" if valid >> i & 1 else "not set up")
        lines.append(f"key {i} ({'working' if i == 0 else 'spare'}): {state}, {f}"
                     + (", signed the running firmware" if running == i else "")
                     + (", THE SHARED TEST KEY: for tests only" if f == shared_test_key() else ""))
    if running > 3:
        lines.append("the running firmware is not signed with a key in use")
    lines.append(f"rollback version: {rollback or 'none'}")
    return "\n".join(lines), prints


def refusals(transmit):
    """`transmit` that returns the status of a refused command, for `Hsm.command`
    to explain, where the device library raises an error."""
    from pico2hsm.errors import APDUError, PINError

    def send(apdu):
        try:
            return transmit(apdu)
        except PINError as e:
            return b"", 0x63C0 | e.retries_remaining if e.retries_remaining else 0x6983
        except APDUError as e:
            return b"", e.sw
    return send


def reader_serial(name):
    """The board's USB serial number, where the system puts it in the reader's
    name: pcsc-lite does, in brackets; Windows doesn't."""
    m = re.search(r"\(([0-9A-Za-z]+)\)[^()]*$", name)
    return m.group(1).upper() if m else None


def ask_serial(transmit):
    """The board's own answer, for systems whose reader names don't show it;
    None from older firmware.  `transmit` gives data, SW1, SW2."""
    question = [0x80, 0x54, 0x6C, 0x00, 0x00]
    for select in (False, True):      # a SELECT would end another program's login
        if select:
            transmit([0x00, 0xA4, 0x04, 0x00, len(AID), *AID, 0x00])
        data, *sw = transmit(question)
        if sw == [0x90, 0x00] and data[:1] == [1] and re.fullmatch(rb"[0-9A-F]+", bytes(data[1:])):
            return bytes(data[1:]).decode()
    return None


def describe(boards):
    return "\n".join(f"  {serial or 'no serial number shown':24}  {n}" for n, serial in boards.items())


def find_boards(names, answers=lambda name: False):
    """Which smart-card readers are HSM boards: those named so, or, where none
    is (an emulator, a reader in between), those where `answers` finds one."""
    return [n for n in names if "pico2hsm" in n.lower()] or [n for n in names if answers(n)]


def choose(names, serial=None, reader=None, ask=lambda name: None):
    """The one board to talk to, never a guess: with several plugged in, a key
    made, a signature or a setting would land on whichever came first.  `ask`
    gets a board's serial number from itself, where its name shows none."""
    if not names:
        raise SystemExit("no HSM found: is it plugged in, and is the smart-card service running?")
    if reader:
        if reader not in names:
            raise SystemExit(f"no HSM at a reader named {reader!r}; found:\n{describe(serials(names, ask))}")
        return reader
    if not serial and len(names) == 1:
        return names[0]
    boards = serials(names, ask)
    if not serial:
        raise SystemExit(f"{len(boards)} HSMs are plugged in, and I won't guess which you mean.  "
                         f"Give --serial NUMBER (or --reader NAME):\n{describe(boards)}")
    match = [n for n in boards if boards[n] == serial.upper()]
    if len(match) == 1:
        return match[0]
    if match:
        raise SystemExit(f"{len(match)} boards show serial number {serial}: unplug all but one, "
                         f"or give --reader NAME\n{describe({n: boards[n] for n in match})}")
    if not all(boards.values()):
        raise SystemExit(f"no HSM shows serial number {serial}.  One that shows none is in use by another "
                         f"program or has older firmware: give --reader NAME\n{describe(boards)}")
    raise SystemExit(f"no HSM with serial number {serial}; found:\n{describe(boards)}")


def serials(names, ask):
    return {n: reader_serial(n) or ask(n) for n in names}


def at_reader(name, talk):
    """What `talk` makes of a connection to one reader; None if there is none."""
    from smartcard.System import readers as pcsc_readers
    try:
        c = next(r for r in pcsc_readers() if str(r) == name).createConnection()
        c.connect()
        try:
            return talk(lambda apdu: c.transmit(list(apdu)))
        finally:
            c.disconnect()
    except Exception:      # no card in it, or one in use
        return None


def readers():
    """The names of the HSM boards at this computer's smart-card readers."""
    from smartcard.System import readers as pcsc_readers

    def answers(name):
        select = [0x00, 0xA4, 0x04, 0x00, len(AID), *AID, 0x00]
        return at_reader(name, lambda transmit: list(transmit(select)[1:]) == [0x90, 0x00])
    return find_boards([str(r) for r in pcsc_readers()], answers)


AID = bytes.fromhex("E82B0601040181C31F0201")     # SC-HSM


def connect(serial=None, reader=None):
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from pico2hsm.device import Pico2HSM
    boards = readers()
    name = choose(boards, serial, reader, lambda n: at_reader(n, ask_serial))
    if len(boards) > 1:
        print(f"board: {reader_serial(name) or serial or name}", file=sys.stderr)
    dev = Pico2HSM(reader_name=name)
    dev.connect()
    dev.select_applet()
    return Hsm(refusals(dev.transmit))


def write(path, data, secret=False):
    # Never overwrite: a share or a backup can be the only copy.
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600 if secret else 0o644)
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    print(f"wrote {path}")


# The firmware's modules (firmware/modules.toml): code, id, name.
MODULES = ((0x01, "mldsa", "Post-quantum keys"), (0x02, "rsa", "RSA"), (0x03, "piv", "PIV smart card"),
           (0x04, "openpgp", "OpenPGP card"), (0x05, "curve25519", "Ed25519 and X25519"),
           (0x06, "threshold", "M-of-N signing"), (0x10, "approved", "Approved algorithms only"),
           (0x11, "deprecated", "Deprecated algorithms"))


def modules(r, want=None):
    """The device's modules as text; `want`: those of the firmware to come.
    Returns the text and whether every stored key stays in reach."""
    if len(r) < 3 or r[0] != 1 or len(r) % 2 == 0:
        raise SystemExit("unknown form of the module report: get a newer version of this tool")
    flags, lines, lost = dict(zip(r[1::2], r[2::2])), [], []
    names = {code: (i, name) for code, i, name in MODULES}
    for code, f in flags.items():
        i, name = names.get(code, (f"{code:02x}", f"module {code:02X}, not known to this tool"))
        there = bool(f & 1) if want is None else i in want or i == "mldsa"
        lines.append(f"{'yes' if f & 1 else 'no ':3}  {name}{', in use' if f & 2 else ''}")
        if f & 2 and not there:
            lost.append(name)
    if lost:
        lines.append(f"\n{'This' if want is None else 'That'} firmware can't use what is stored for: {', '.join(lost)}.\n"
                     "It stays on the device, and works again with a firmware that has the module.")
    return "\n".join(lines), not lost


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    def which(p, **default):
        p.add_argument("--serial", metavar="NUMBER", **default,
                       help="the board with this serial number, as `boards` shows it (or set HSM_SERIAL)")
        p.add_argument("--reader", metavar="NAME", **default,
                       help="the board at this smart-card reader, where no serial number shows")
    which(ap)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def cmd(name, *args, key=True, board=True):
        p = sub.add_parser(name)
        if board:
            which(p, default=argparse.SUPPRESS)     # before or after the command
        if key:
            p.add_argument("--key", type=int, required=True, help="key reference, 1 to 251")
        for flags, kw in args:
            p.add_argument(flags, **kw)
    out = ("--out", {"required": True})
    days = lambda n: ("--days", {"type": int, "default": n})
    path_len = ("--path-len", {"type": int, "help": "how many levels of CAs may follow"})
    ca, csr = ("--ca", {"required": True}), ("--csr", {"required": True})
    files = lambda flag, text: (flag, {"required": True, "help": text})
    cmd("keygen", ("--pub", {"required": True}),
        ("--algorithm", {"choices": ALGORITHMS, "help": f"default: {DEFAULT}"}),
        ("--allow-hash", {"action": "store_true",
                          "help": "let the key sign a hash too, which the device can't check"}),
        ("--in-chip", {"action": "store_true",
                       "help": "make the key in the W72 signing chip (ball version), for an "
                               "issuing CA: it can't be backed up"}))
    many = lambda flag, **kw: (flag, {"action": "append", "default": [], **kw})
    where = (many("--crl-url", metavar="URL", help="where the CA signing this publishes its CRL"),
             many("--issuer-url", metavar="URL", help="where that CA's own certificate is (DER)"),
             many("--purpose", choices=PURPOSES, help="what the certificate is for; can be repeated"))
    cmd("root", ("--cn", {"required": True}), days(3650), path_len, out)
    cmd("csr", ("--cn", {"required": True}), out)
    cmd("intermediate", ca, csr, days(1825), ("--path-len", {"type": int, "default": 0}), *where, out)
    cmd("issue", ca, ("--csr", {}), ("--public-key", {"metavar": "PUB", "help": "instead of --csr, "
        "for an ML-KEM key; with --cn"}), ("--cn", {"help": "the name, with --public-key"}),
        days(90), *where, out)
    cmd("decapsulate", files("--ciphertext", "what the other side sent"),
        files("--out", "for the 32-byte secret"))
    cmd("crl", ca, ("--revoke", {"action": "append", "default": [], "metavar": "CERT"}),
        ("--previous", {"help": "the CRL this one replaces: its entries are kept"}), days(30), out)
    cmd("backup", out)
    cmd("import", ("file", {}))
    holder_key = ("--key", {"required": True, "help": "the holder's .key file"})
    share = ("--share", {"required": True})
    cmd("holder-key", ("--name", {"required": True, "help": "writes NAME.key and NAME.pub"}),
        key=False, board=False)
    cmd("split", ("--threshold", {"type": int, "default": 2}),
        ("--holder", {"action": "append", "default": [], "metavar": "PUB",
                      "help": "a holder's .pub file; once for each share"}),
        ("--shares", {"type": int, "help": "instead of --holder: this many shares in clear"}),
        ("--out-prefix", {"default": "share"}), key=False)
    cmd("check", holder_key, share, ("--backup", {"action": "append", "default": []}), key=False,
        board=False)
    cmd("reseal", holder_key, share, ("--to", {"required": True, "help": "the board's key"}), out,
        key=False, board=False)
    cmd("restore", ("files", {"nargs": "*", "help": "shares in clear"}),
        ("--board-key", {"help": "write the board's key here, then ask for the shares"}), key=False)
    cmd("verify", ("files", {"nargs": "+"}),
        ("--backup", {"action": "append", "default": []}), key=False, board=False)
    cmd("touch", ("state", {"choices": ("on", "off"), "help": "whether signing needs a press"}))
    cmd("boards", key=False, board=False)
    cmd("status", key=False)
    cmd("modules", ("--want", {"metavar": "MODULES", "help": "the modules of the firmware you want to load, "
                               "such as rsa+piv, or base for none"}), key=False)
    cmd("signing-chip", ("--pair", {"action": "store_true",
                                    "help": "tie this board and its W72 together, once and for good"}),
        key=False)
    cmd("set-up", ("--tries", {"type": int, "default": 3, "choices": range(1, 16), "metavar": "1-15",
                                "help": "wrong user PINs until it is blocked (default 3)"}),
        ("--dkek-shares", {"type": int, "help": "for backups in the SmartCard-HSM's way"}),
        ("--pins-from", {"choices": ("box", "pc"), "help": "for a box with keys: only those (as it comes), "
                         "or the computer too, which OpenBao needs"}), key=False)
    cmd("new-user-pin", key=False)
    cmd("change-pin", ("--so", {"action": "store_true", "help": "the SO-PIN"}), key=False)
    cmd("pins-from", ("where", {"choices": ("box", "pc")}), key=False)
    cmd("update-mode", key=False)
    cmd("boot-keys", key=False)
    cmd("retire-boot-key", ("slot", {"type": int, "choices": (0, 1)}), key=False)
    cmd("text", ("file", {"help": "share key, encrypted share or backup"}), key=False, board=False)
    p = sub.add_parser("health", help="state of the three key store copies")
    p.add_argument("--check", action="store_true", help="check and repair every copy first (user PIN)")
    which(p, default=argparse.SUPPRESS)
    a = ap.parse_args()
    if a.serial and a.reader:
        raise SystemExit("give --serial or --reader, not both")
    chosen = {"serial": a.serial, "reader": a.reader}
    if not (a.serial or a.reader) and os.environ.get("HSM_SERIAL"):
        chosen["serial"] = os.environ["HSM_SERIAL"]
    if a.cmd == "boards":
        found = readers()
        print(describe(serials(found, lambda n: at_reader(n, ask_serial))) if found else "no HSM found")
        return

    pem = serialization.Encoding.PEM
    read = read_file
    if a.cmd == "text":
        print(as_text(read(a.file)))
        return
    if a.cmd == "verify":
        dkek = combine([read(f) for f in a.files])
        print(f"these {len(a.files)} shares belong together and give their key")
        for f in a.backup:
            pub, kind = open_backup(dkek, read(f))
            print(f"{f}: opens; {kind.name}, public key SHA-256 {hashlib.sha256(pub).hexdigest()}")
        return
    if a.cmd == "holder-key":
        phrase = getpass.getpass("New passphrase: ")
        if len(phrase) < 12:
            raise SystemExit("at least 12 characters")
        if phrase != getpass.getpass("New passphrase again: "):
            raise SystemExit("they differ")
        key = ShareKey()
        write(f"{a.name}.key", lock_key(key, phrase), secret=True)
        write(f"{a.name}.pub", key.public)
        print(f"fingerprint: {fingerprint(key.public)}\n"
              "Hand over the .pub file, and read out the fingerprint yourself.\n"
              "Without the .key file and its passphrase, the share is lost.")
        return
    if a.cmd in ("check", "reseal"):
        key = unlock_key(read(a.key), getpass.getpass("Passphrase: "))
        plain = key.open(read(a.share))
        split_id, threshold, count, x, _, kcv = read_share(plain)
        print(f"share {x} of {count} from split {split_id.hex()}; any {threshold} restore")
        if a.cmd == "reseal":
            board = read(a.to)
            read_public(board)
            print(f"fingerprint of the key it goes to: {fingerprint(board)}")
            if input("Does the board's operator read out the same? [yes/no] ") != "yes":
                raise SystemExit("not encrypted for it")
            write(a.out, seal(plain, board))
        for f in getattr(a, "backup", []):
            if read(f)[:8] != kcv:
                raise SystemExit(f"{f}: needs the shares of another split")
            print(f"{f}: made under this split's key")
        return
    if a.cmd == "split":
        if bool(a.holder) == bool(a.shares):
            raise SystemExit("give --holder for each share (or --shares N for shares in clear)")
        holders = [read(f) for f in a.holder]
        for f, h in zip(a.holder, holders):
            read_public(h)
            print(f"{f}: {fingerprint(h)}")
        if len(set(holders)) != len(holders):
            raise SystemExit("two of these keys are the same")
        if holders and input("Did each holder read out the same? [yes/no] ") != "yes":
            raise SystemExit("nothing done")
    if a.cmd == "restore" and bool(a.files) == bool(a.board_key):
        raise SystemExit("give --board-key FILE (or the files of shares in clear)")
    if a.cmd in ("intermediate", "issue"):
        more = extras(a.crl_url, a.issuer_url, a.purpose, a.cmd == "intermediate")   # before any PIN or press
    if a.cmd == "issue" and (bool(a.csr) == bool(a.public_key) or bool(a.public_key) != bool(a.cn)):
        raise SystemExit("give --csr FILE, or for an ML-KEM key --public-key FILE and --cn NAME")
    if a.cmd == "keygen":
        kind = ALGORITHMS[a.algorithm or DEFAULT]
        if a.allow_hash and not kind.signs:
            raise SystemExit("--allow-hash is for keys that sign")
    if a.cmd == "keygen" and a.in_chip:
        if kind.name != "ML-DSA-87":
            raise SystemExit("the signing chip makes ML-DSA-87 keys only")
        if a.allow_hash:
            raise SystemExit("keys in the signing chip never sign a hash: leave out --allow-hash")
        print("This key exists only in this board's signing chip.  There is no backup: if the board\n"
              "or the chip breaks, the CA needs a new key and a new certificate.")
        if input("Make it there? [yes/no] ") != "yes":
            raise SystemExit("nothing done")
    # Without a choice, `connect` takes the only board there is, or refuses.
    hsm = connect(**chosen) if any(chosen.values()) else connect()
    if a.cmd == "signing-chip":
        if a.pair:
            if signing_chip(hsm.command(0x80, 0x54, 0x69, 0))[1]:
                raise SystemExit("already paired")
            print("Pairing sends the link's key across the board once, in clear, and lasts for good.\n"
                  "Lock the W72 first: locking it later loses the pairing and every key in it.")
            if input("Pair them now? [yes/no] ") != "yes":
                raise SystemExit("not paired")
            hsm.login(True)
            print("press APPROVE on the device", file=sys.stderr)
            hsm.command(0x80, 0x54, 0x69, 1)
        text, ready = signing_chip(hsm.command(0x80, 0x54, 0x69, 0))
        print(text)
        if pin := hsm.w72_pin():
            (chosen, is_set, tries, _), keys = pin
            print(f"  its PIN: {f'set, {tries} tries left' if is_set else 'not set (new-user-pin, with switch 7 on)'}\n"
                  f"  switch 7: the user PIN is {'its own' if chosen else 'the main chip' + chr(39) + 's'}\n"
                  f"  keys: {', '.join(map(str, keys)) or 'none'}")
        if not ready:
            raise SystemExit(1)
        return
    if a.cmd == "status":
        text, good = self_test(hsm.command(0x80, 0x54, 0x64, 0))
        print(text)
        try:
            text, chip_good = secure_chip(hsm.command(0x80, 0x54, 0x6A, 0))
        except SystemExit:
            text, chip_good = "secure chip: this firmware can't tell", True
        print(text)
        print("PINs come from " + {"pc": "the computer (the box has no keys)", "box": "the box's keys only",
                                   "either": "the box's keys or the computer"}[hsm.pin_entry()])
        if not (good and chip_good):
            raise SystemExit(1)
        return
    if a.cmd == "modules":
        want = None if a.want is None else {m for m in a.want.split("+") if m != "base"}
        if unknown := (want or set()) - {i for _, i, _ in MODULES}:
            raise SystemExit(f"no module called {', '.join(sorted(unknown))}")
        text, good = modules(hsm.command(0x80, 0x54, 0x6B, 0), want)
        print(text)
        if not good:
            raise SystemExit(1)
        return
    if a.cmd in ("boot-keys", "retire-boot-key"):
        text, prints = boot_keys(hsm.command(0x80, 0x54, 0x67, 0))
        print(text)
        if a.cmd == "boot-keys":
            return
        print(f"\nRetiring key {a.slot} is for good: the board will never run firmware signed with\n"
              "it again, and no key can be added.  The board allows it only while it runs firmware\n"
              "signed with the other key.")
        if input("Type the first 8 characters of that key's fingerprint: ") != prints[a.slot][:8]:
            raise SystemExit("not retired")
    if a.cmd == "health":
        if a.check:
            hsm.login(False)
        text, good = health(hsm.command(0x80, 0x54, 0x48, int(a.check)))
        print(text)
        if not good:
            raise SystemExit("needs attention: make a backup now")
        return
    if a.cmd == "set-up":
        print("A set-up wipes every key of the HSM applet, for good (not PIV's and OpenPGP's).")
        if input("Go on? [yes/no] ") != "yes":
            raise SystemExit("nothing done")
        if a.pins_from:
            hsm.take_pins_from(a.pins_from)
        hsm.set_up(a.tries, a.dkek_shares)
        print("set up")
        return
    if a.cmd == "change-pin":
        hsm.change_pin(a.so)
        print("changed")
        return
    if a.cmd in ("new-user-pin", "pins-from"):
        hsm.login(True)
        if a.cmd == "new-user-pin":
            hsm.new_user_pin()
            print("changed")
        else:
            hsm.take_pins_from(a.where)
            print("from now on PINs come from " + ("the box's keys only" if a.where == "box" else
                  "the computer too: a program there can read them.  Unplug the box once"))
        return
    hsm.login(a.cmd in ("split", "restore", "touch", "update-mode", "retire-boot-key"))
    if a.cmd == "keygen":
        key = serialization.load_der_public_key(spki(hsm.generate(a.key, kind, a.allow_hash, a.in_chip)))
        write(a.pub, key.public_bytes(pem, serialization.PublicFormat.SubjectPublicKeyInfo))
        print(f"{kind.name} key {a.key}")
    elif a.cmd == "decapsulate":
        write(a.out, hsm.decapsulate(a.key, read(a.ciphertext)), secret=True)
    elif a.cmd == "root":
        if a.key in (hsm.w72_pin() or ((), []))[1]:
            raise SystemExit(f"key {a.key} is in the W72 and has no backup: a root belongs in the main chip")
        write(a.out, root(hsm, a.key, a.cn, a.days, a.path_len).public_bytes(pem))
    elif a.cmd == "csr":
        write(a.out, request(hsm, a.key, a.cn).public_bytes(pem))
    elif a.cmd in ("issue", "intermediate"):
        ca = x509.load_pem_x509_certificate(read(a.ca))
        csr = x509.load_pem_x509_csr(read(a.csr)) if a.csr else unproven(read(a.public_key), a.cn)
        as_ca = a.cmd == "intermediate"
        cert = issue(hsm, a.key, ca, csr, a.days, as_ca, a.path_len if as_ca else None,
                     more)
        write(a.out, cert.public_bytes(pem))
        print(f"for {cert.subject.rfc4514_string() or 'no subject name'}")
        for e in cert.extensions:
            if isinstance(e.value, x509.SubjectAlternativeName):
                print("alternative names:", ", ".join(str(n.value) for n in e.value))
    elif a.cmd == "crl":
        certs = [x509.load_pem_x509_certificate(read(f)) for f in a.revoke]
        previous = x509.load_pem_x509_crl(read(a.previous)) if a.previous else None
        ca = x509.load_pem_x509_certificate(read(a.ca))
        write(a.out, revocation_list(hsm, a.key, ca, certs, a.days, previous).public_bytes(pem))
    elif a.cmd == "touch":
        print("press APPROVE on the device", file=sys.stderr)
        hsm.command(0x80, 0x54, 0x65, a.key, bytes([a.state == "off"]))
        print(f"key {a.key} signs {'after a press' if a.state == 'on' else 'WITHOUT a press'}")
    elif a.cmd == "retire-boot-key":
        print("press APPROVE on the device", file=sys.stderr)
        answer = hsm.command(0x80, 0x54, 0x67, 0x80 | a.slot, bytes.fromhex(prints[a.slot]))
        print(boot_keys(answer)[0])
    elif a.cmd == "update-mode":
        print("press APPROVE on the device", file=sys.stderr)
        hsm.command(0x80, 0x54, 0x66, 0)
        print("the device restarts as a USB boot device; load a signed image with picotool")
    elif a.cmd == "backup":
        print("press APPROVE on the device", file=sys.stderr)
        try:
            write(a.out, hsm.command(0x80, 0x72, a.key, 0x92))
        except SystemExit as e:
            raise SystemExit(f"{e}\n(a key made with --in-chip has no backup, and others need "
                             "`split` or `restore` first)") from None
    elif a.cmd == "import":
        hsm.command(0x80, 0x74, a.key, 0x93, read(a.file))
        print("imported")
    elif a.cmd == "split":
        paths = ([f"{a.out_prefix}-{pathlib.Path(f).stem}.sealed" for f in a.holder]
                 or [f"{a.out_prefix}{x}.bin" for x in range(1, a.shares + 1)])
        if len(set(paths)) != len(paths):
            raise SystemExit("two of the holders' files have the same name")
        if any(os.path.exists(p) for p in paths):
            raise SystemExit("share files with these names exist already")
        print("press APPROVE on the device", file=sys.stderr)
        hsm.command(0x80, 0x54, 0x61, 0, bytes([a.threshold, len(paths)]))
        for x, p in enumerate(paths, 1):
            write(p, hsm.command(0x80, 0x54, 0x62, x, holders[x - 1] if holders else b""), secret=True)
        print(f"DKEK set; any {a.threshold} of the {len(paths)} files restore it")
    elif a.cmd == "restore":
        missing = None
        if a.board_key:
            try:
                board = hsm.command(0x80, 0x54, 0x68, 2)
            except SystemExit:
                board = hsm.command(0x80, 0x54, 0x68, 0)   # firmware before version 2 of the keys
            write(a.board_key, board)
            print(f"fingerprint: {fingerprint(board)}\n"
                  "Send this file to the holders, and read out the fingerprint yourself.  It is\n"
                  "good only until this command ends, so leave it running.")
            while missing != 0:
                f = input("file with a share for this board (empty to stop): ").strip()
                if not f:
                    break
                try:
                    missing = hsm.command(0x80, 0x54, 0x63, 1, read(f))[0]
                    print("accepted" + (f", {missing} more needed" if missing else ""))
                except (OSError, SystemExit) as e:
                    print(e)
        for f in a.files:
            missing = hsm.command(0x80, 0x54, 0x63, 0, read(f))[0]
        if missing != 0:
            raise SystemExit("not restored: more shares are needed")
        print("DKEK restored")


if __name__ == "__main__":
    main()
