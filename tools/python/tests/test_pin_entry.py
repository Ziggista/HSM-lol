"""PINs of mldsa-ca.py: typed on a box that has keys, asked for here otherwise."""
import importlib.util
import pathlib

import pytest

pytest.importorskip("cryptography", minversion="47")

_path = pathlib.Path(__file__).parents[1] / "mldsa-ca.py"
_spec = importlib.util.spec_from_file_location("mldsa_ca_pins", _path)
ca = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca)


def box(monkeypatch, *args, source, answers=(), typed="648219"):
    """The command line against a box that takes PINs from: None (no keys), 0 or 1."""
    sent, answers = [], dict(answers)

    def device(apdu):
        sent.append(bytes(apdu))
        if apdu[1:3] == b"\x5C\1":
            return (b"", 0x6D00) if source is None else (bytes([1, source]), 0x9000)
        return b"", answers.get(apdu[1], 0x9000)
    monkeypatch.setattr(ca, "connect", lambda *_: ca.Hsm(device))
    monkeypatch.setattr(ca.getpass, "getpass", lambda p: "3537363231383830" if "SO" in p else typed)
    monkeypatch.setattr(ca, "input", lambda p: "yes", raising=False)
    monkeypatch.setattr(ca.sys, "argv", ["mldsa-ca.py", *args])
    try:
        ca.main()
        return sent, None
    except SystemExit as e:
        return sent, str(e.code)


def test_a_box_with_keys_is_never_sent_a_pin(monkeypatch):
    monkeypatch.setattr(ca.getpass, "getpass", None)
    for args, asks in ((("set-up",), "80500000 80020001 910103"), (("change-pin",), "00240181"),
                       (("change-pin", "--so"), "00240188"), (("new-user-pin",), "002C0281")):
        sent, refused = box(monkeypatch, *args, source=0)
        assert not refused
        assert sent[-1][:4] == b"\x80\x5C\0\0" and sent[-1][7:-2] == bytes.fromhex(asks)
        assert not [s for s in sent if b"648219" in s or bytes.fromhex("3537363231383830") in s]
    for sw, says in ((0x6401, "cancelled"), (0x6402, "differ"), (0x6408, "in time")):
        assert says in box(monkeypatch, "change-pin", source=0, answers={0x5C: sw})[1]


def test_pins_from_the_computer(monkeypatch):
    for source in (None, 1):
        sent, refused = box(monkeypatch, "set-up", "--tries", "5", source=source)
        assert not refused and sent[-1][1] == 0x50
        assert sent[-1][7:-2] == bytes.fromhex("80020001 910105 82083537363231383830 8106") + b"648219"
        sent, refused = box(monkeypatch, "change-pin", source=source)
        assert not refused and sent[-1][7:-2] == b"\x80\x06648219\x81\x06648219"
    # A PIN that the keys can't type is for boxes without keys.
    assert not box(monkeypatch, "set-up", source=None, typed="secret!")[1]
    assert "keys for 0 to 9" in box(monkeypatch, "set-up", source=1, typed="secret!")[1]


def test_a_box_that_takes_both_lets_the_person_choose(monkeypatch):
    monkeypatch.setattr(ca.getpass, "getpass", lambda p: "")
    sent = []
    hsm = ca.Hsm(lambda apdu: (sent.append(bytes(apdu)), (b"\1\1", 0x9000))[1])
    hsm.login()
    assert sent[-1][7:-2] == bytes.fromhex("00200081")


def test_where_pins_come_from(monkeypatch):
    sent, refused = box(monkeypatch, "pins-from", "pc", source=0)
    assert not refused and [s[1:4] for s in sent if s[1] == 0x5C and s[2] != 1] == [b"\x5C\0\0", b"\x5C\2\1"]
    assert "no keys" in box(monkeypatch, "pins-from", "pc", source=None)[1]
