"""mldsa-ca.py against `softsign`, the device's post-quantum code on the host.

Set SOFTSIGN to the binary: `cargo build --release --example softsign` in
`pqc/`.  OpenSSL (through `cryptography`) checks the result.
"""
import importlib.util
import os
import pathlib
import subprocess

import pytest

pytest.importorskip("cryptography", minversion="47")
from cryptography import x509
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, mldsa, mlkem

SOFTSIGN = os.environ.get("SOFTSIGN")
pytestmark = pytest.mark.skipif(not SOFTSIGN, reason="SOFTSIGN not set")

_path = pathlib.Path(__file__).parents[1] / "mldsa-ca.py"
_spec = importlib.util.spec_from_file_location("mldsa_ca", _path)
ca = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca)


def soft(kind, op, data=b""):
    seed = "11" * (32 if kind.signs else 64)
    return subprocess.run([SOFTSIGN, kind.name, seed, op], input=data, capture_output=True, check=True).stdout


KINDS = {a.id: a for a in ca.ALGORITHMS.values()}
# Key number to algorithm.
KEYS = {1: "ml-dsa-87", 2: "ml-dsa-65", 3: "ml-kem-1024", 4: "ml-kem-768"}


def transmit(apdu):
    """The commands the certificate path uses, and decapsulation."""
    ins, p1, p2 = apdu[1:4]
    data = apdu[7:-2]
    if (ins, p1) == (0x54, 0x60):
        return soft(ca.ALGORITHMS[KEYS[p2]], "pub"), 0x9000
    kind = ca.ALGORITHMS[KEYS[p1]]
    if ins == 0x68 and p2 - kind.id in (0, 1):
        return soft(kind, "mu" if p2 > kind.id else "sign", data), 0x9000
    if ins == 0x62 and p2 == kind.id:
        return soft(kind, "decapsulate", data), 0x9000
    return b"", 0x6D00


HSM = ca.Hsm(transmit)


@pytest.mark.parametrize("n", [1, 2])
def test_root_and_leaf_verify(n):
    root = ca.root(HSM, n, "Lab Root", 3650)
    root.verify_directly_issued_by(root)
    key = ec.generate_private_key(ec.SECP256R1())
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "leaf.lab")])
    csr = x509.CertificateSigningRequestBuilder().subject_name(name).sign(key, hashes.SHA256())
    leaf = ca.issue(HSM, n, root, csr, 90)
    leaf.verify_directly_issued_by(root)
    assert leaf.subject == name
    assert not leaf.extensions.get_extension_for_class(x509.BasicConstraints).value.ca

    bad = bytearray(leaf.public_bytes(serialization.Encoding.DER))
    bad[-1] ^= 1
    with pytest.raises(InvalidSignature):
        x509.load_der_x509_certificate(bytes(bad)).verify_directly_issued_by(root)


@pytest.mark.parametrize("n", [1, 2])
def test_long_message_uses_external_mu(n):
    message = b"x" * 5000
    pk = HSM.public_key(n)
    sig = HSM.sign(n, pk, message)
    serialization.load_der_public_key(ca.spki(pk)).verify(sig, message)


def test_a_65_issuing_ca_under_an_87_root():
    root = ca.root(HSM, 1, "Lab Root", 3650, 1)
    mid = ca.issue(HSM, 1, root, ca.request(HSM, 2, "Lab Issuing CA"), 1825, True, 0)
    mid.verify_directly_issued_by(root)
    assert isinstance(mid.public_key(), mldsa.MLDSA65PublicKey)
    ca.issue(HSM, 2, mid, ec_csr("x"), 9).verify_directly_issued_by(mid)


@pytest.mark.parametrize("n,kind", [(3, mlkem.MLKEM1024PublicKey), (4, mlkem.MLKEM768PublicKey)])
def test_an_ml_kem_key_gets_a_certificate_and_opens(n, kind):
    root = ca.root(HSM, 1, "Lab Root", 3650)
    pem = serialization.load_der_public_key(ca.spki(HSM.public_key(n))).public_bytes(
        serialization.Encoding.PEM, serialization.PublicFormat.SubjectPublicKeyInfo)
    cert = ca.issue(HSM, 1, root, ca.unproven(pem, "files"), 90)
    cert.verify_directly_issued_by(root)
    usage = get(cert, x509.KeyUsage)
    assert usage.critical and usage.value.key_encipherment and not usage.value.digital_signature
    public = cert.public_key()
    assert isinstance(public, kind)
    secret, ct = public.encapsulate()
    assert HSM.decapsulate(n, ct) == secret
    for refused in (lambda: HSM.decapsulate(n, ct[1:]), lambda: HSM.decapsulate(1, ct),
                    lambda: ca.request(HSM, n, "x")):
        with pytest.raises(SystemExit):
            refused()
    signing = root.public_key().public_bytes(serialization.Encoding.PEM,
                                             serialization.PublicFormat.SubjectPublicKeyInfo)
    with pytest.raises(SystemExit, match="makes a CSR"):
        ca.unproven(signing, "x")


def test_so_pin_is_eight_bytes_from_hex():
    assert ca.so_pin("3537363231383830") == b"57621880"
    for bad in ("57621880", "353736323138383", "zz37363231383830"):
        with pytest.raises(SystemExit):
            ca.so_pin(bad)


CN = x509.NameOID.COMMON_NAME


def name(text):
    return x509.Name([x509.NameAttribute(CN, text)] if text else [])


def ec_csr(cn, names=None):
    b = x509.CertificateSigningRequestBuilder().subject_name(name(cn))
    if names:
        b = b.add_extension(x509.SubjectAlternativeName([x509.DNSName(n) for n in names]), False)
    # An extension the CA must not copy.
    b = b.add_extension(x509.BasicConstraints(ca=True, path_length=None), True)
    return b.sign(ec.generate_private_key(ec.SECP256R1()), hashes.SHA256())


def test_intermediate_leaf_and_names():
    root = ca.root(HSM, 1, "Lab Root", 3650, 1)
    csr = ca.request(HSM, 1, "Lab Issuing CA")
    assert csr.is_signature_valid
    mid = ca.issue(HSM, 1, root, csr, 1825, True, 0)
    mid.verify_directly_issued_by(root)
    basic = mid.extensions.get_extension_for_class(x509.BasicConstraints)
    assert basic.critical and basic.value == x509.BasicConstraints(True, 0)

    leaf = ca.issue(HSM, 1, mid, ec_csr("www.lab", ["www.lab", "alt.lab"]), 90)
    leaf.verify_directly_issued_by(mid)
    san = leaf.extensions.get_extension_for_class(x509.SubjectAlternativeName)
    assert san.value.get_values_for_type(x509.DNSName) == ["www.lab", "alt.lab"]
    assert not san.critical
    assert not leaf.extensions.get_extension_for_class(x509.BasicConstraints).value.ca
    unnamed = ca.issue(HSM, 1, mid, ec_csr("", ["only.lab"]), 90)
    assert unnamed.extensions.get_extension_for_class(x509.SubjectAlternativeName).critical

    for bad in (lambda: ca.issue(HSM, 1, mid, csr, 90, True, 0),      # below path length 0
                lambda: ca.issue(HSM, 1, root, csr, 90, True, 1),     # not smaller than the root's
                lambda: ca.issue(HSM, 1, mid, ec_csr("x"), 2000),     # outlives its CA
                lambda: ca.issue(HSM, 1, mid, ec_csr(""), 90),        # nameless
                lambda: ca.issue(HSM, 1, leaf, ec_csr("x"), 10)):     # not a CA
        with pytest.raises(SystemExit):
            bad()


def test_crl_grows():
    root = ca.root(HSM, 1, "Lab Root", 3650)
    a, b = (ca.issue(HSM, 1, root, ec_csr(n), 90) for n in "ab")
    empty = ca.revocation_list(HSM, 1, root, [], 30)
    assert len(empty) == 0
    first = ca.revocation_list(HSM, 1, root, [a], 30, empty)
    second = ca.revocation_list(HSM, 1, root, [b, a], 30, first)
    assert second.is_signature_valid(root.public_key())
    assert {r.serial_number for r in second} == {a.serial_number, b.serial_number}
    assert second.extensions.get_extension_for_class(x509.CRLNumber).value.crl_number == 3
    other = ca.root(HSM, 1, "Other Root", 3650)
    with pytest.raises(SystemExit):
        ca.revocation_list(HSM, 1, other, [a], 30)
    with pytest.raises(SystemExit):
        ca.revocation_list(HSM, 1, other, [], 30, first)


def shares(secret, threshold, count):
    """A split written independently of the tool: evaluate a random polynomial."""
    coefficients = [secret] + [os.urandom(32) for _ in range(threshold - 1)]
    out = []
    for x in range(1, count + 1):
        y = bytes(32)
        for c in reversed(coefficients):
            y = bytes(ca.gf_mul(v, x) ^ k for v, k in zip(y, c))
        body = b"P2KS\1" + b"abcd" + bytes([threshold, count, x]) + y + ca.hashlib.sha256(secret).digest()[:8]
        out.append(body + ca.hashlib.sha256(body).digest()[:4])
    return out


def test_shares_are_checked_together():
    secret = bytes(range(32))
    s = shares(secret, 2, 3)
    for pick in ((0, 1), (0, 2), (2, 1), (0, 1, 2)):
        assert ca.combine([s[i] for i in pick]) == secret
    wrong = bytearray(s[2])
    wrong[20] ^= 1
    fixed = bytes(wrong[:52]) + ca.hashlib.sha256(wrong[:52]).digest()[:4]
    for bad in ([s[0]], [s[0], s[0]], [s[0], bytes(wrong)], [s[0], fixed], [s[0], s[1], fixed],
                [s[0], shares(bytes(32), 2, 3)[1]]):
        with pytest.raises(SystemExit):
            ca.combine(bad)


# The blobs of `fixed_blob` in firmware/src/security/pq_blob.rs, without the KCV.
BLOBS = (
    "d502" + "42" * 32 + "d92da2d55a632a0be17d9a30c3fd317a75d2ccdb18cb9c861363af1b7c90fd6d1dbd0b2f17d31fcbd2bdcd3762fa8bcf",
    "d802" + "42" * 32 + "5ef7af8ab23da6d3756b4ba61d4476149043a4f80882c1cefcdaa530c60a155690aff20d40dc166fd573c8f7e8191d8f",
    "da02" + "42" * 32 + "dc9f3132365b7b4779d0b0dd536397571b2bc86532eeed2e45444f50fabbb4a6b1325115add6dc171b5fa571f8c8a79f854e44182ca5a9b8c9b4093c6a05ee4e4078c695008c90e1aedc544f631eec91",
    "db02" + "42" * 32 + "30c7366a04b0f57ff8239d90c475e46e861fe7377195558bcea62f474af01ef06c8eecd6e1e6a5261e9bffa46f70a2e03e9cea77c3bfc6975288241b65533a30ebf7c4ea399f1d5de9a44fd996b4a336",
)


@pytest.mark.parametrize("blob,private", list(zip(BLOBS, (
    mldsa.MLDSA65PrivateKey, mldsa.MLDSA87PrivateKey, mlkem.MLKEM768PrivateKey, mlkem.MLKEM1024PrivateKey))))
def test_a_backup_from_the_firmware_opens(blob, private):
    dkek = b"\x09" * 32
    blob = ca.hashlib.sha256(dkek).digest()[:8] + bytes.fromhex(blob)
    public, kind = ca.open_backup(dkek, blob)
    assert public == private.from_seed_bytes(b"\x07" * (32 if kind.signs else 64)).public_key().public_bytes_raw()
    assert kind is KINDS[blob[8]]
    for bad in ((bytes(32), blob), (dkek, blob[:-1] + b"\0")):
        with pytest.raises(SystemExit):
            ca.open_backup(*bad)


def test_reports():
    good = bytes([1, 3]) + bytes(18)
    assert ca.health(good)[1]
    assert not ca.health(bytes([1, 1]) + bytes(18))[1]
    text, ok = ca.health(bytes([1, 3]) + b"\0\2" + bytes(8) + b"\0\1" + bytes(6))
    assert not ok and "internal flash: 2" in text and "beyond repair: 1" in text
    assert ca.self_test(bytes([1, 1, 0, 1, 0]))[1]
    text, ok = ca.self_test(bytes([1, 0, 13, 2, 0]))
    assert not ok and "firmware image" in text


def test_boot_key_report():
    a, b = b"\x0a" * 32, bytes.fromhex(ca.shared_test_key())
    text, prints = ca.boot_keys(bytes([1, 1, 3, 13, 1, 1]) + a + b)
    assert prints == [a.hex(), b.hex()]
    lines = text.splitlines()
    assert "key 0 (working): retired" in lines[1] and "TEST" not in lines[1]
    assert "in use" in lines[2] and "signed the running" in lines[2] and "TEST KEY" in lines[2]
    assert "OFF" in ca.boot_keys(bytes([1, 0, 0, 0, 255, 0]) + bytes(64))[0]


def test_new_holder_keys_are_of_the_newer_kind():
    assert len(ca.ShareKey().public) == 1665


@pytest.mark.parametrize("version", [1, 2])
def test_a_share_opens_for_its_holder_only(version):
    share = shares(bytes(range(32)), 2, 3)[0]
    alice, bob = ca.ShareKey(version=version), ca.ShareKey(version=version)
    sealed = ca.seal(share, alice.public)
    assert len(sealed) == {1: 1222, 2: 1734}[version] and share[12:44] not in sealed
    assert alice.open(sealed) == share
    for other in (bob, ca.ShareKey(version=3 - version)):
        with pytest.raises(SystemExit, match="another key"):
            other.open(sealed)
    for at in (0, 5, 40, 70, 700, len(sealed) - 1):
        bad = bytearray(sealed)
        bad[at] ^= 1
        with pytest.raises(SystemExit):
            alice.open(bytes(bad))
    with pytest.raises(SystemExit, match="not a key"):
        ca.seal(share, alice.public[:-1])
    off_curve = bytearray(alice.public)
    off_curve[40] ^= 1
    with pytest.raises(SystemExit, match="not a key"):
        ca.seal(share, bytes(off_curve))


@pytest.mark.parametrize("version", [1, 2])
def test_holder_key_file(version):
    key = ca.ShareKey(version=version)
    data = ca.lock_key(key, "correct horse battery")
    assert key.raw() not in data and key.raw()[32:] not in data
    assert ca.unlock_key(data, "correct horse battery").public == key.public
    with pytest.raises(SystemExit, match="passphrase"):
        ca.unlock_key(data, "correct horse batterY")


def test_holders_are_confirmed_before_the_device_is_used(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for n in "ab":
        (tmp_path / f"{n}.pub").write_bytes(ca.ShareKey().public)
    (tmp_path / "c.pub").write_bytes((tmp_path / "a.pub").read_bytes())
    monkeypatch.setattr(ca, "connect", lambda: pytest.fail("device used"))
    monkeypatch.setattr("builtins.input", lambda _: "no")
    for args in (["--holder", "a.pub", "--holder", "b.pub"],
                 ["--holder", "a.pub", "--holder", "c.pub"], []):
        monkeypatch.setattr("sys.argv", ["x", "split", *args])
        with pytest.raises(SystemExit, match="nothing done|the same|give --holder"):
            ca.main()


def test_files_as_the_serial_port_shows_them(tmp_path):
    holder = ca.ShareKey()
    sealed = ca.seal(bytes(56), holder.public)
    backup = bytes(8) + bytes([ca.ALGORITHMS["ml-dsa-87"].id, 2]) + bytes(60)
    for data, label in ((holder.public, "HSM SHARE KEY"), (sealed, "HSM SHARE"), (backup, "HSM KEY BACKUP")):
        f = tmp_path / "f"
        f.write_bytes(data)
        assert ca.read_file(f) == data
        text = ca.as_text(data)
        assert text.startswith(f"-----BEGIN {label}-----\n") and max(map(len, text.split("\n"))) == 64
        # A terminal's log, with what was said around it.
        f.write_bytes(b"user> BK 1\r\n" + text.replace("\n", "\r\n").encode() + b"\r\nOK\r\n")
        assert ca.read_file(f) == data
        f.write_bytes(2 * text.encode())
        with pytest.raises(SystemExit, match="more than one"):
            ca.read_file(f)
        f.write_bytes(text.encode().replace(b"\n", b"\n*", 2))
        with pytest.raises(SystemExit, match="damaged"):
            ca.read_file(f)
    for secret in (b"P2KS\1" + bytes(51), ca.lock_key(holder, "x" * 12)):
        with pytest.raises(SystemExit, match="secret"):
            ca.as_text(secret)


def test_secure_chip_report():
    assert "guards" in ca.secure_chip(b"\2\1\1")[0]
    assert "published" in ca.secure_chip(b"\2\1\0")[0]
    assert "NONE" in ca.secure_chip(bytes(3))[0]
    assert not ca.secure_chip(b"\3\0\0")[1]
    full = ca.secure_chip(b"\2\1\1\0\7" + (5000).to_bytes(4, "big"))[0]
    assert "so far: 7" in full and "5000 bytes" in full
    assert "bytes" not in ca.secure_chip(b"\2\3\1\0\0" + b"\xff" * 4)[0]
    assert "bytes" not in ca.secure_chip(bytes(9))[0]


def get(cert, kind):
    return cert.extensions.get_extension_for_class(kind)


def test_addresses_and_purposes():
    root = ca.root(HSM, 1, "Lab Root", 3650, 1)
    mid = ca.issue(HSM, 1, root, ca.request(HSM, 1, "Lab Issuing CA"), 1825, True, 0,
                   ca.extras(["http://pki.lab/root.crl"], ["http://pki.lab/root.cer"], ["server", "client"], True))
    urls = ["http://a.lab/i.crl", "http://b.lab/i.crl"]
    leaf = ca.issue(HSM, 1, mid, ec_csr("www.lab", ["www.lab"]), 90,
                    more=ca.extras(urls, ["http://a.lab/i.cer"], ["server"]))
    leaf.verify_directly_issued_by(mid)
    point, = get(leaf, x509.CRLDistributionPoints).value
    assert [n.value for n in point.full_name] == urls
    where, = get(leaf, x509.AuthorityInformationAccess).value
    assert where.access_method == x509.AuthorityInformationAccessOID.CA_ISSUERS
    assert where.access_location.value == "http://a.lab/i.cer"
    purpose = get(leaf, x509.ExtendedKeyUsage)
    assert list(purpose.value) == [x509.ExtendedKeyUsageOID.SERVER_AUTH] and not purpose.critical
    # None of them unless asked for.
    plain = {e.oid for e in ca.issue(HSM, 1, root, ec_csr("x"), 9).extensions}
    assert not plain & {point.oid for point in (x509.CRLDistributionPoints, x509.AuthorityInformationAccess,
                                                x509.ExtendedKeyUsage)}
    # A CA with purposes limits what it issues.
    for more in (ca.extras(purposes=["code"]), ()):
        with pytest.raises(SystemExit):
            ca.issue(HSM, 1, mid, ec_csr("x"), 9, more=more)


def test_purposes_with_rules_of_their_own():
    root = ca.root(HSM, 1, "Lab Root", 3650)
    stamp = ca.issue(HSM, 1, root, ec_csr("tsa"), 9, more=ca.extras(purposes=["timestamp"]))
    assert get(stamp, x509.ExtendedKeyUsage).critical
    ocsp = ca.issue(HSM, 1, root, ec_csr("ocsp"), 9, more=ca.extras(purposes=["ocsp"]))
    assert get(ocsp, x509.OCSPNoCheck)
    with pytest.raises(SystemExit):
        ca.extras(purposes=["timestamp", "server"])


@pytest.mark.parametrize("url", ["https://pki.lab/x.crl", "pki.lab/x.crl", "http://", "http://a b", "http://ä.lab/x",
                                 "file:///x", "http://a/\n"])
def test_bad_addresses(url):
    with pytest.raises(SystemExit):
        ca.address(url)


def run(monkeypatch, *args, answer="yes", pairing=1, w72=b"\0\1\5\0\3"):
    """The command line against a device that records what it is sent."""
    sent = []

    def device(apdu):
        sent.append(bytes(apdu))
        if apdu[1] == 0x46:
            return soft(KINDS.get(apdu[10], ca.ALGORITHMS["ml-dsa-65"]), "pub"), 0x9000
        if apdu[1:4] == b"\x54\x69\2":
            return w72, 0x9000
        if apdu[1:3] == b"\x54\x69":
            now = 1 if any(x[1:4] == b"\x54\x69\1" for x in sent) else pairing
            return bytes([now, 0x1F, 1, 0]), 0x9000
        return b"", 0x9000
    monkeypatch.setattr(ca, "connect", lambda: ca.Hsm(device))
    monkeypatch.setattr(ca.getpass, "getpass", lambda p: "3537363231383830" if "SO" in p else "648219")
    monkeypatch.setattr(ca, "input", lambda p: answer, raising=False)
    monkeypatch.setattr(ca.sys, "argv", ["mldsa-ca.py", *args])
    try:
        ca.main()
        return sent, None
    except SystemExit as e:
        return sent, str(e.code)


def test_keys_in_the_signing_chip(tmp_path, monkeypatch, capsys):
    keygen = ("keygen", "--key", "3", "--pub", str(tmp_path / "chip.pub"), "--in-chip")
    sent, refused = run(monkeypatch, *keygen, "--allow-hash")
    assert refused and not sent
    sent, refused = run(monkeypatch, *keygen, answer="no")
    assert refused and not sent
    sent, refused = run(monkeypatch, *keygen)
    assert not refused and sent[-1][1:4] == b"\x46\x03\0" and sent[-1][7:-2] == bytes.fromhex("5F2901DC")
    assert "no backup" in capsys.readouterr().out
    sent, refused = run(monkeypatch, "keygen", "--key", "4", "--pub", str(tmp_path / "main.pub"))
    assert not refused and sent[-1][7:-2] == bytes.fromhex("5F2901D8")
    for name, sends in (("ml-dsa-65", "5F2901D5"), ("ml-kem-1024", "5F2901DB")):
        sent, refused = run(monkeypatch, "keygen", "--key", "4", "--algorithm", name,
                            "--pub", str(tmp_path / f"{name}.pub"))
        assert not refused and sent[-1][7:-2] == bytes.fromhex(sends)
    # The W72 has one kind of key, and an ML-KEM key has nothing to hash.
    for bad in (("--in-chip", "--algorithm", "ml-dsa-65"), ("--allow-hash", "--algorithm", "ml-kem-768")):
        sent, refused = run(monkeypatch, "keygen", "--key", "4", "--pub", str(tmp_path / "x"), *bad)
        assert refused and not sent


def test_no_root_in_the_signing_chip(tmp_path, monkeypatch):
    root = ("root", "--cn", "Lab Root", "--out", str(tmp_path / "root.pem"), "--key")
    sent, refused = run(monkeypatch, *root, "3")
    assert "in the W72" in refused and not any(s[1] == 0x68 for s in sent)


def test_issue_wants_a_request_or_a_key_with_a_name(monkeypatch):
    for more in ((), ("--csr", "a", "--public-key", "b", "--cn", "c"), ("--public-key", "b"), ("--csr", "a", "--cn", "c")):
        sent, refused = run(monkeypatch, "issue", "--key", "1", "--ca", "x", "--out", "y", *more)
        assert "give --csr" in refused and not sent


def test_signing_chip_pairing(monkeypatch, capsys):
    sent, refused = run(monkeypatch, "signing-chip")
    assert not refused and [s[1:4] for s in sent] == [b"\x54\x69\0", b"\x54\x69\2"]      # looks only, no PIN
    out = capsys.readouterr().out
    assert "paired" in out and "set, 5 tries left" in out and "the main chip's" in out and "keys: 3" in out
    assert run(monkeypatch, "signing-chip", pairing=0)[1]
    sent, refused = run(monkeypatch, "signing-chip", "--pair")
    assert refused == "already paired" and [s[1:4] for s in sent] == [b"\x54\x69\0"]
    sent, refused = run(monkeypatch, "signing-chip", "--pair", answer="no", pairing=0)
    assert refused and [s[1:4] for s in sent] == [b"\x54\x69\0"]
    sent, refused = run(monkeypatch, "signing-chip", "--pair", pairing=0)
    assert not refused
    sent.pop(1)     # "do you have keys to type the PIN on?"
    assert [s[1:4] for s in sent] == [b"\x54\x69\0", b"\x20\0\x88", b"\x54\x69\1", b"\x54\x69\0", b"\x54\x69\2"]


def test_a_refusal_is_explained():
    """The device library raises; the tool says what happened."""
    import sys
    sys.path.insert(0, str(_path.parent))
    from pico2hsm.errors import APDUError, PINError
    for error, text in ((APDUError(0x6600), "nobody pressed"), (APDUError(0x6F10), "W72"),
                        (APDUError(0x6A88), "6A88"), (PINError(retries_remaining=2), "2 attempts left"),
                        (PINError(retries_remaining=0), "blocked")):
        def fail(apdu):
            raise error
        with pytest.raises(SystemExit, match=text):
            ca.Hsm(ca.refusals(fail)).command(0x80, 0x68, 1, 0xD5)
