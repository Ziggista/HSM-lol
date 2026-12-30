"""mldsa-ca.py against `softsign`, the device's ML-DSA code on the host.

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
from cryptography.hazmat.primitives.asymmetric import ec

SOFTSIGN = os.environ.get("SOFTSIGN")
pytestmark = pytest.mark.skipif(not SOFTSIGN, reason="SOFTSIGN not set")

_path = pathlib.Path(__file__).parents[1] / "mldsa-ca.py"
_spec = importlib.util.spec_from_file_location("mldsa_ca", _path)
ca = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca)


def soft(op, data=b""):
    return subprocess.run([SOFTSIGN, "11" * 32, op], input=data, capture_output=True, check=True).stdout


def transmit(apdu):
    """The three commands the certificate path uses."""
    ins, p1, p2 = apdu[1:4]
    data = apdu[7:-2]
    if (ins, p1) == (0x54, 0x60):
        return soft("pub"), 0x9000
    if ins == 0x68:
        return soft({0xD5: "sign", 0xD6: "mu"}[p2], data), 0x9000
    return b"", 0x6D00


HSM = ca.Hsm(transmit)


def test_root_and_leaf_verify():
    root = ca.root(HSM, 1, "Lab Root", 3650)
    root.verify_directly_issued_by(root)
    key = ec.generate_private_key(ec.SECP256R1())
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "leaf.lab")])
    csr = x509.CertificateSigningRequestBuilder().subject_name(name).sign(key, hashes.SHA256())
    leaf = ca.issue(HSM, 1, root, csr, 90)
    leaf.verify_directly_issued_by(root)
    assert leaf.subject == name
    assert not leaf.extensions.get_extension_for_class(x509.BasicConstraints).value.ca

    bad = bytearray(leaf.public_bytes(serialization.Encoding.DER))
    bad[-1] ^= 1
    with pytest.raises(InvalidSignature):
        x509.load_der_x509_certificate(bytes(bad)).verify_directly_issued_by(root)


def test_long_message_uses_external_mu():
    message = b"x" * 5000
    pk = HSM.public_key(1)
    sig = HSM.sign(1, pk, message)
    serialization.load_der_public_key(ca.spki(pk)).verify(sig, message)


def test_so_pin_is_eight_bytes_from_hex():
    assert ca.so_pin("3537363231383830") == b"57621880"
    for bad in ("57621880", "353736323138383", "zz37363231383830"):
        with pytest.raises(SystemExit):
            ca.so_pin(bad)
