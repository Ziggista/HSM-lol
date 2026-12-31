"""mldsa-ca.py chooses one board by serial number, and never guesses."""
import importlib.util
import pathlib
import sys
import types

import pytest

pytest.importorskip("cryptography", minversion="47")

_path = pathlib.Path(__file__).parents[1] / "mldsa-ca.py"
_spec = importlib.util.spec_from_file_location("mldsa_ca_boards", _path)
ca = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca)

A = "pico2hsm pico2hsm SC-HSM [CCID Interface] (E66141040396962A) 00 00"
B = "pico2hsm pico2hsm SC-HSM [CCID Interface] (E661410403AA11BB) 01 00"
OTHER = "Yubico YubiKey OTP+FIDO+CCID (0012345678) 02 00"
WIN0, WIN1 = "pico2hsm pico2hsm SC-HSM 0", "pico2hsm pico2hsm SC-HSM 1"
VIRTUAL = ["Virtual PCD 00 00", "Virtual PCD 00 01"]


def refused(*args, **kw):
    with pytest.raises(SystemExit) as e:
        ca.choose(*args, **kw)
    return str(e.value)


def test_serial_from_the_reader_name():
    assert ca.reader_serial(A) == "E66141040396962A"
    assert ca.reader_serial(WIN0) is None
    assert ca.reader_serial("pico2hsm (lab) SC-HSM (e661) 00 00") == "E661"


def test_other_cards_are_not_boards():
    assert ca.find_boards([OTHER, A]) == [A]
    assert ca.find_boards([OTHER]) == []


def test_unnamed_readers_count_only_if_an_hsm_answers():
    assert ca.find_boards(VIRTUAL, lambda n: n.endswith("00 00")) == VIRTUAL[:1]
    asked = []
    assert ca.find_boards([OTHER, A], lambda n: asked.append(n)) == [A] and not asked


def test_one_board_needs_no_choice():
    assert ca.choose([A]) == A
    assert ca.choose([WIN0]) == WIN0


def test_several_boards_and_no_choice_is_refused():
    text = refused([A, B])
    assert "won't guess" in text and "E66141040396962A" in text and "E661410403AA11BB" in text
    assert "won't guess" in refused([WIN0, WIN1])


def test_choice_by_serial_in_either_case():
    assert ca.choose([A, B], serial="E661410403AA11BB") == B
    assert ca.choose([A, B], serial="e66141040396962a") == A
    assert ca.choose([B], serial="E661410403AA11BB") == B


def test_a_wrong_serial_is_refused_even_with_one_board():
    assert "no HSM with serial number" in refused([A], serial="E661410403AA11BB")
    assert "no HSM with serial number" in refused([A, B], serial="E661")      # no part matches


def test_two_boards_with_one_serial_are_refused():
    twin = A.replace("00 00", "03 00")
    assert "2 boards show serial number" in refused([A, twin], serial="E66141040396962A")


def test_serial_where_names_show_none():
    assert "--reader" in refused([WIN0, WIN1], serial="E66141040396962A")


def test_serial_from_the_board_where_names_show_none():
    ask = {WIN0: "E66141040396962A", WIN1: "E661410403AA11BB"}.get
    assert ca.choose([WIN0, WIN1], serial="e661410403aa11bb", ask=ask) == WIN1
    text = refused([WIN0, WIN1], ask=ask)
    assert "won't guess" in text and "E66141040396962A" in text and "E661410403AA11BB" in text
    assert "no HSM with serial number" in refused([WIN0], serial="E661", ask=ask)
    assert "2 boards show" in refused([WIN0, WIN1], serial="0001", ask=lambda n: "0001")
    # One is in use elsewhere: it may be the right one.
    assert "--reader" in refused([WIN0, WIN1], serial="E661410403AA11BB", ask={WIN0: "E66141040396962A"}.get)
    # A name that shows the number is not asked.
    assert ca.choose([A, B], serial="E661410403AA11BB", ask=lambda n: 1 / 0) == B


def test_a_board_is_asked_and_selected_only_if_it_has_to_be():
    def board(answers):
        sent = []

        def transmit(apdu):
            sent.append(apdu[1])
            return answers.pop(0)
        return ca.ask_serial(transmit), sent
    good = ([1, *b"E661410403AA11BB"], 0x90, 0x00)
    assert board([good]) == ("E661410403AA11BB", [0x54])
    # Another applet was selected.
    assert board([([], 0x6D, 0x00), ([], 0x90, 0x00), good]) == ("E661410403AA11BB", [0x54, 0xA4, 0x54])
    # Older firmware, and answers that are no serial number.
    for bad in (([], 0x6A, 0x86), ([2, 65], 0x90, 0x00), ([1], 0x90, 0x00), ([1, 0x1B], 0x90, 0x00)):
        assert board([bad, ([], 0x90, 0x00), bad])[0] is None


def test_choice_by_reader_name():
    assert ca.choose([WIN0, WIN1], reader=WIN1) == WIN1
    assert "no HSM at a reader named" in refused([WIN0, WIN1], reader="pico2hsm")
    assert "no HSM at a reader named" in refused([A], reader=OTHER)


def test_nothing_plugged_in():
    assert "no HSM found" in refused([])
    assert "no HSM found" in refused([], serial="E66141040396962A")


class Reader:
    def __init__(self, name, log):
        self.name, self.log = name, log

    def __str__(self):
        return self.name

    def createConnection(self):
        reader = self

        class Connection:
            def connect(self):
                reader.log.append(reader.name)

            def disconnect(self):
                pass

            def transmit(self, apdu):
                return [], 0x90, 0x00
        return Connection()


@pytest.fixture
def plugged(monkeypatch):
    """A fake PC/SC with boards A and B and another card; the log names what was opened."""
    log = []
    system = types.ModuleType("smartcard.System")
    system.readers = lambda: [Reader(n, log) for n in (OTHER, A, B)]
    util = types.ModuleType("smartcard.util")
    util.toBytes = util.toHexString = None
    monkeypatch.setitem(sys.modules, "smartcard", types.ModuleType("smartcard"))
    monkeypatch.setitem(sys.modules, "smartcard.System", system)
    monkeypatch.setitem(sys.modules, "smartcard.util", util)
    monkeypatch.delenv("HSM_SERIAL", raising=False)
    return log


def run(monkeypatch, *argv):
    monkeypatch.setattr(sys, "argv", ["mldsa-ca.py", *argv])
    ca.main()


def test_tool_opens_only_the_chosen_board(plugged, monkeypatch, capsys):
    seen = []
    monkeypatch.setattr(ca.Hsm, "command", lambda self, *a: seen.append(a) or b"")
    monkeypatch.setattr(ca.Hsm, "login", lambda self, security_officer=False: None)
    for argv in (["--serial", "E661410403AA11BB", "update-mode"],
                 ["update-mode", "--serial", "E661410403AA11BB"]):
        plugged.clear()
        run(monkeypatch, *argv)
        assert plugged == [B]
    monkeypatch.setenv("HSM_SERIAL", "E66141040396962A")
    plugged.clear()
    run(monkeypatch, "update-mode")
    assert plugged == [A]
    plugged.clear()
    run(monkeypatch, "--serial", "E661410403AA11BB", "update-mode")    # the command line wins
    assert plugged == [B]
    assert "board: E661410403AA11BB" in capsys.readouterr().err


def test_tool_refuses_to_guess_and_opens_nothing(plugged, monkeypatch):
    with pytest.raises(SystemExit) as e:
        run(monkeypatch, "update-mode")
    assert "won't guess" in str(e.value) and plugged == []


def test_boards_lists_them(plugged, monkeypatch, capsys):
    run(monkeypatch, "boards")
    out = capsys.readouterr().out
    assert "E66141040396962A" in out and "E661410403AA11BB" in out and "Yubico" not in out
    assert plugged == []
