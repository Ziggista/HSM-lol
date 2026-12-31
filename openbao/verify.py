#!/usr/bin/env python3
"""Check what OpenBao issued, with OpenSSL's code instead of Go's.

verify.py ROOT.pem INTERMEDIATE.pem LEAF.pem CRL.pem OCSP.der BITS      (OCSP.der may be "")
Fails unless everything is signed with ML-DSA-BITS, the chain holds, and the
list and the OCSP reply say that the leaf is revoked.
"""
import sys

from cryptography import x509
from cryptography.hazmat.primitives import serialization
from cryptography.x509 import ocsp

root, issuing, leaf = (x509.load_pem_x509_certificate(open(p, "rb").read()) for p in sys.argv[1:4])
crl = x509.load_pem_x509_crl(open(sys.argv[4], "rb").read())
raw = open(sys.argv[5], "rb").read() if sys.argv[5] else b""
reply = ocsp.load_der_ocsp_response(raw) if raw else None
oid = "2.16.840.1.101.3.4.3." + {"44": "17", "65": "18", "87": "19"}[sys.argv[6]]

for name, signed in ("root", root), ("issuing CA", issuing), ("leaf", leaf), ("CRL", crl), ("OCSP reply", reply):
    if signed:
        assert signed.signature_algorithm_oid.dotted_string == oid, f"{name}: {signed.signature_algorithm_oid}"
root.verify_directly_issued_by(root)
issuing.verify_directly_issued_by(root)
leaf.verify_directly_issued_by(issuing)
assert crl.is_signature_valid(issuing.public_key()), "CRL signature"
assert crl.get_revoked_certificate_by_serial_number(leaf.serial_number), "leaf not in the CRL"
if reply:
    issuing.public_key().verify(reply.signature, reply.tbs_response_bytes)
    assert reply.serial_number == leaf.serial_number and reply.certificate_status == ocsp.OCSPCertStatus.REVOKED
print(f"leaf {len(leaf.public_bytes(serialization.Encoding.DER))} bytes, OCSP reply {len(raw)} bytes")
