"""One choice of modules on an emulated board: what is built in works, what is
left out is refused, and the board's own report says which is which.

    HSM_MODULES=rsa+piv EMU_ELF=... python3 -m pytest tests/test_modules.py

`tools/modules.py test` builds each choice and runs this for it.
"""
import hashlib
import os
import pathlib
import tomllib

import pytest
from cryptography.hazmat.decrepit.ciphers.algorithms import TripleDES
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec, ed25519
from cryptography.hazmat.primitives.asymmetric.utils import Prehashed, encode_dss_signature
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes

from device import Device
from test_emulated import K256, MLDSA, MLKEM1024, P256, P384, RSA2048, back, check, clean, find, generate, ready

if "HSM_MODULES" not in os.environ:
    pytest.skip("HSM_MODULES not set", allow_module_level=True)
CHOSEN = {m for m in os.environ["HSM_MODULES"].split("+") if m != "base"}
CATALOG = tomllib.loads((pathlib.Path(__file__).resolve().parents[2] / "firmware/modules.toml").read_text())["module"]
INSTALLED, HAS_DATA = 1, 2
PIV = bytes.fromhex("A000000308000010000100")
OPENPGP = bytes.fromhex("D27600012401")
MANAGEMENT_KEY = bytes(range(1, 9)) * 3
HASH = Prehashed(hashes.SHA384())
OLD = "deprecated" in CHOSEN  # P-256, 3DES and so on


def report(d):
    d.select()
    r = d.ok(0x80, 0x54, 0x6B, 0)
    assert r[0] == 1
    codes = dict(zip(r[1::2], r[2::2]))
    return {m["id"]: codes[m["code"]] for m in CATALOG}


def test_the_board_reports_its_modules():
    with Device() as d:
        got = report(d)
        want = {m["id"] for m in CATALOG if m.get("always")} | CHOSEN
        assert {i for i, f in got.items() if f & INSTALLED} == want
        assert not any(f & HAS_DATA for f in got.values()), "a new board is empty"
        # The approved-mode byte of the self-test status agrees.
        assert d.ok(0x80, 0x54, 0x64, 0)[4] == ("approved" in CHOSEN)


@pytest.mark.parametrize("algorithm", [MLDSA, MLKEM1024, P384])
def test_ca_keys_work_in_every_build(algorithm):
    with ready() as d:
        public = generate(d, 1, algorithm)
        check(d, 1, algorithm, public)
        d.restart()
        back(d)
        check(d, 1, algorithm, public)
        assert bool(report(d)["mldsa"] & HAS_DATA) == (algorithm in (MLDSA, MLKEM1024))
        clean(d)


def test_rsa():
    with ready() as d:
        if "rsa" not in CHOSEN:
            sw = d.send(0x00, 0x46, 1, 0, bytes([0x5F, 0x29, 1, RSA2048]))[1]
            assert sw != 0x9000
            check(d, 2, P384, generate(d, 2, P384))
            return
        public = generate(d, 1, RSA2048)
        check(d, 1, RSA2048, public)
        assert report(d)["rsa"] & HAS_DATA


@pytest.mark.parametrize("algorithm", [P256, K256])
def test_small_curves_are_switched_off(algorithm):
    with ready() as d:
        if OLD:
            check(d, 1, algorithm, generate(d, 1, algorithm))
            assert report(d)["deprecated"] & HAS_DATA
        else:
            assert d.send(0x00, 0x46, 1, 0, bytes([0x5F, 0x29, 1, algorithm]))[1] == 0x6D00


def test_sha1_is_switched_off():
    with ready() as d:
        generate(d, 1, P384)
        d.ok(0x80, 0x68, 1, 0x74, b"x" * 40)  # ECDSA with SHA-384 on the card
        assert (d.send(0x80, 0x68, 1, 0x71, b"x" * 40)[1] == 0x9000) == OLD


def raw_signature(sig):
    n = len(sig) // 2
    return encode_dss_signature(int.from_bytes(sig[:n], "big"), int.from_bytes(sig[n:], "big"))


def test_piv():
    with ready() as d:
        if "piv" not in CHOSEN:
            assert d.send(0x00, 0xA4, 4, 0, PIV)[1] == 0x6A82
            return
        d.ok(0x00, 0xA4, 4, 0, PIV)
        # Prove the management key: AES-192, or 3DES if that is on.
        n, ref = (8, 0x03) if OLD else (16, 0x0A)
        cipher = Cipher((TripleDES if OLD else algorithms.AES)(MANAGEMENT_KEY), modes.ECB())
        witness = d.ok(0x00, 0x87, ref, 0x9B, bytes.fromhex("7C028000"))[4:]
        assert len(witness) == n
        plain, challenge = cipher.decryptor().update(witness), os.urandom(n)
        body = bytes([0x80, n]) + plain + bytes([0x81, n]) + challenge
        answer = d.ok(0x00, 0x87, ref, 0x9B, bytes([0x7C, len(body)]) + body)
        assert answer[4:] == cipher.encryptor().update(challenge)
        made = d.ok(0x00, 0x47, 0, 0x9A, bytes.fromhex("AC03800114"))
        # P-256, in another slot.
        assert d.send(0x00, 0x47, 0, 0x9C, bytes.fromhex("AC03800111"))[1] == (0x9000 if OLD else 0x6A81)
        public = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP384R1(), find(made, b"\x86"))
        d.ok(0x00, 0x20, 0, 0x80, b"123456\xff\xff")
        digest = hashlib.sha384(b"module test").digest()
        got = d.ok(0x00, 0x87, 0x14, 0x9A, b"\x7c\x34\x82\x00\x81\x30" + digest)
        public.verify(find(got, b"\x82"), digest, ec.ECDSA(HASH))
        got = report(d)
        assert got["piv"] & HAS_DATA and bool(got["deprecated"] & HAS_DATA) == OLD
        clean(d)


def test_openpgp():
    with ready() as d:
        if "openpgp" not in CHOSEN:
            assert d.send(0x00, 0xA4, 4, 0, OPENPGP)[1] == 0x6A82
            return
        d.ok(0x00, 0xA4, 4, 0, OPENPGP)
        d.ok(0x00, 0x20, 0, 0x83, b"12345678")
        point = find(d.ok(0x00, 0x47, 0x80, 0, bytes.fromhex("B600")), b"\x86")
        public = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1() if OLD else ec.SECP384R1(), point)
        d.ok(0x00, 0x20, 0, 0x81, b"123456")
        digest = hashlib.sha384(b"module test").digest()
        sig = d.ok(0x00, 0x2A, 0x9E, 0x9A, digest)
        public.verify(raw_signature(sig), digest, ec.ECDSA(HASH))
        got = report(d)
        assert got["openpgp"] & HAS_DATA and not got["curve25519"] & HAS_DATA
        clean(d)


def test_curve25519():
    if "openpgp" not in CHOSEN:
        pytest.skip("no OpenPGP")
    attributes = bytes.fromhex("162B06010401DA470F01")
    with ready() as d:
        d.ok(0x00, 0xA4, 4, 0, OPENPGP)
        d.ok(0x00, 0x20, 0, 0x83, b"12345678")
        sw = d.send(0x00, 0xDA, 0, 0xC1, attributes)[1]
        if "curve25519" not in CHOSEN:
            assert sw != 0x9000
            return
        assert sw == 0x9000
        point = find(d.ok(0x00, 0x47, 0x80, 0, bytes.fromhex("B600")), b"\x86")
        d.ok(0x00, 0x20, 0, 0x81, b"123456")
        sig = d.ok(0x00, 0x2A, 0x9E, 0x9A, b"module test")
        ed25519.Ed25519PublicKey.from_public_bytes(point[-32:]).verify(sig, b"module test")
        assert report(d)["curve25519"] & HAS_DATA
