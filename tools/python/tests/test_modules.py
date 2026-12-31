"""`mldsa-ca.py modules`: the device's report as people read it."""
import importlib.util
import pathlib
import tomllib

import pytest

pytest.importorskip("cryptography", minversion="47")
HERE = pathlib.Path(__file__)
_spec = importlib.util.spec_from_file_location("mldsa_ca_modules", HERE.parents[1] / "mldsa-ca.py")
ca = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca)

# ML-DSA in use, RSA in use, PIV there but empty, OpenPGP left out but in use.
REPORT = bytes.fromhex("01" "0103" "0203" "0301" "0402" "0500" "1000")


def test_the_table_is_the_catalogue():
    listed = tomllib.loads((HERE.parents[3] / "firmware/modules.toml").read_text())["module"]
    assert [(m["code"], m["id"], m["name"]) for m in listed] == list(ca.MODULES)


def test_now():
    text, good = ca.modules(REPORT)
    assert "yes  RSA, in use" in text and "no   OpenPGP card, in use" in text
    assert not good and text.count("stored for: OpenPGP card.") == 1


def test_before_an_update():
    assert ca.modules(REPORT, {"rsa", "openpgp"})[1]
    text, good = ca.modules(REPORT, {"openpgp", "piv"})
    assert not good and "stored for: RSA." in text
    # A module that a newer firmware has and this tool doesn't know.
    text, good = ca.modules(REPORT + b"\x20\x02", {"rsa", "openpgp"})
    assert not good and "module 20" in text


def test_an_unknown_form_is_refused():
    for r in (b"", b"\x02\x01\x01", b"\x01\x01"):
        with pytest.raises(SystemExit):
            ca.modules(r)
