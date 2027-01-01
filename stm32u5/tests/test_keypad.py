"""PINs typed on the keys of "Large" rev C, on an emulated board.  Emulated
are the key contacts, the diodes and wires between them and the chip, and the
screen's text; the secure chip doesn't answer here (the firmware's own tests
have one).  docs/STM32U5.md says what that leaves out."""
import os
import struct
import time

import pytest

from device import Dead, Device
from test_emulated import MLDSA, P384, check, clean, generate

USER, SO = "64A21F", "57621880ABCDEF01"
SO_BYTES = bytes.fromhex(SO)
ENTER_USER, ENTER_SO = "ENTER USER PIN", "ENTER SO PIN"


def pad(*head, more=b""):
    data = bytes(head) + more
    return bytes([0x80, 0x5C, 0, 0, len(data)]) + data


VERIFY = pad(0, 0x20, 0, 0x81)
VERIFY_SO = pad(0, 0x20, 0, 0x88)


def boxed():
    """A new box with its key board."""
    d = Device()
    d.switches(keys=True)
    d.restart()
    d.switches(keys=True)
    d.select()
    return d


def set_up(d, user=USER, so=SO):
    assert d.ask_pins(pad(0x80, 0x50, 0, 0, more=b"\x91\1\3"), ("NEW SO PIN", so), ("REPEAT SO PIN", so),
                      ("NEW USER PIN", user), ("REPEAT USER PIN", user)) == 0x9000


def tries(d, p2=0x81):
    return d.send(0, 0x20, 0, p2)[1]


def login(d, pin=USER):
    return d.ask_pins(VERIFY, (ENTER_USER, pin))


def no_pin_in(sent, *pins):
    """In no form: as typed, as bytes, as the PIN's own bytes in hex."""
    for p in pins:
        forms = [p.encode(), p.lower().encode(), p.encode().hex().encode(), p.encode().hex().upper().encode()]
        if len(p) % 2 == 0:
            forms.append(bytes.fromhex(p))
        for f in forms:
            assert f not in sent and f[::-1] not in sent, f"{p} was sent"


def test_a_login_on_the_box_signs_and_the_pc_never_sees_the_pin():
    with boxed() as d:
        set_up(d)
        assert login(d) == 0x9000
        assert d.reads("PIN OK")
        d.button(1)
        public = generate(d, 1, P384)
        check(d, 1, P384, public)
        d.button(0)
        assert d.ask_pins(VERIFY_SO, (ENTER_SO, SO)) == 0x9000
        assert login(d, "64A210") == 0x63C2
        assert d.reads("WRONG PIN")
        assert "2 tries left" in " ".join(d.screen())
        no_pin_in(d.sent, USER, SO, "64A210")
        clean(d)


def test_all_sixteen_characters_and_back():
    with boxed() as d:
        set_up(d, "0123456789ABCDEF")
        assert login(d, "0123456789ABCDEF") == 0x9000
        assert login(d, "0123456799<<89ABCD00<<EF") == 0x9000
        assert login(d, "0123456789ABCDE") == 0x63C2


def test_keys_held_together_type_nothing():
    with boxed() as d:
        set_up(d)
        d._send(b"A", VERIFY)
        d.reads(ENTER_USER)
        d.type("64")
        # A pair, three that look like a fourth, and a key held over.
        for keys in ("12", "0A", "0A1", "147", "ABCDEF", "<\r"):
            d.down(keys)
            time.sleep(0.08)
            d.down()
            time.sleep(0.08)
        seen = d.reads("**")
        assert seen[16:32].rstrip() == "**", seen
        d.type("A21F\r")
        assert d.after() == b"\x90\0"


def test_a_pin_over_usb_costs_nothing_until_the_officer_allows_it():
    with boxed() as d:
        set_up(d)
        for ins, p1, p2, data in ((0x20, 0, 0x81, USER.encode()), (0x20, 0, 0x88, SO_BYTES), (0x24, 0, 0x81, bytes(12)),
                                  (0x2C, 2, 0x81, b"111111"), (0x26, 0, 0, b""), (0x50, 0, 0, b"\x82\x08" + SO_BYTES)):
            for _ in range(4):
                assert d.send(0, ins, p1, p2, data)[1] == 0x6985
        assert (tries(d), tries(d, 0x88)) == (0x63C3, 0x63C5)
        allow = (0x80, 0x5C, 2, 1)
        assert d.send(*allow)[1] == 0x6982
        assert d.ask_pins(VERIFY_SO, (ENTER_SO, SO)) == 0x9000
        d._send(b"A", bytes(allow))
        d.reads("LET THE PC SEND")
        d._send(b"B", b"\1")
        assert d.after() == b"\x90\0"
        d.restart()
        d.select()
        assert d.ok(0x80, 0x5C, 1, 0) == b"\1\1", "it stays so"
        assert d.send(0, 0x20, 0, 0x81, USER.encode())[1] == 0x9000


def test_pins_set_from_the_pc_work_on_the_keys_and_the_other_way_round():
    with boxed() as d:
        d.button(1)
        d.ok(0x80, 0x5C, 2, 1)
        d.button(0)
        d.ok(0x80, 0x50, 0, 0, b"\x82\x08" + SO_BYTES + b"\x81\6" + USER.encode())
        assert d.ask_pins(VERIFY_SO, (ENTER_SO, SO)) == 0x9000
        new = "1122334455667788"
        assert d.ask_pins(pad(0, 0x24, 0, 0x88), ("OLD SO PIN", SO), ("NEW SO PIN", new),
                          ("REPEAT SO PIN", new)) == 0x9000
        assert d.send(0, 0x20, 0, 0x88, bytes.fromhex(new))[1] == 0x9000


def test_wrong_pins_block_it_and_a_power_cut_gives_no_free_guess():
    with boxed() as d:
        set_up(d)
        # The plug pulled while the try is written, to its first copy and to
        # its second.
        left = 3
        for writes in (1, 2):
            d.cut_after(writes, only_tries=True)
            with pytest.raises(Dead):
                login(d, "111111")
            d.select()
            now = tries(d) & 0xF
            assert now in ((left, left - 1) if writes == 1 else (left - 1,)), (writes, left, now)
            left = now
        while left:
            left -= 1
            assert login(d, "111111") == (0x63C0 + left if left else 0x6983)
        assert d.ask_pins(VERIFY) == 0x6983, "nothing is asked for"
        assert d.reads("PIN BLOCKED")
        assert d.ask_pins(VERIFY_SO, (ENTER_SO, SO)) == 0x9000
        assert d.ask_pins(pad(0, 0x2C, 2, 0x81), ("NEW USER PIN", "777777"), ("REPEAT USER PIN", "777777")) == 0x9000
        assert login(d, "777777") == 0x9000


def test_cancel_unplug_and_the_wipe_switch_end_it():
    with boxed() as d:
        set_up(d)
        d._send(b"A", VERIFY)
        d.reads(ENTER_USER)
        d.type("64<<<")
        assert d.after() == b"\x64\1"
        assert "CANCELLED" in d.reads("CANCELLED")
        d.wait_screen("HSM ready", 10)

        d._send(b"A", VERIFY)
        d.reads(ENTER_USER)
        d.type("64A")
        d._send(b"S")
        assert d.after(b"S") == b""
        d.wait_screen("HSM ready", 10)
        d.select()

        d._send(b"A", VERIFY)
        d.reads(ENTER_USER)
        d.type("64A")
        d._send(b"P", bytes([32 | 1]))
        assert d.after() == b"\x69\x85"
        d.wait_screen("ZEROISE ARMED")
        d.switches(keys=True)
        d.wait_screen("HSM ready")
        assert tries(d) == 0x63C3
        assert login(d) == 0x9000


def test_time_out_and_no_approve_light_while_typing():
    with boxed() as d:
        set_up(d)
        d.approve_light(), d.screen()  # forgets that it was on
        start = time.time()
        d._send(b"A", VERIFY)
        d.reads(ENTER_USER)
        d._send(b"B", b"\1")
        assert d.after(timeout=90) == b"\x64\x08"
        assert 55 < time.time() - start < 75
        lights = d.info()["lights"]
        assert not lights & 12, "APPROVE's light was on"
        assert "Check DIP 1-3" in d.reads("NO KEY PRESSED")
        assert tries(d) == 0x63C3


def test_the_readers_own_command():
    """What a USB driver sends for a reader with a PIN pad."""
    with boxed() as d:
        set_up(d)
        secure = bytes([0, 30, 0x82, 0, 0, 16, 6, 2, 1, 9, 4, 0, 0, 0, 0, 0, 0x20, 0, 0x81])
        assert d.ask_pins(secure, (ENTER_USER, USER), kind=b"V") == 0x9000
        d._send(b"V", secure)
        d.reads(ENTER_USER)
        d.type("<")
        assert d.after(b"V") == b"\xEF"


@pytest.mark.parametrize("module,aid,ref,first,wrong", [
    ("piv", "A000000308000010000100", 0x80, "123456", "999999"),
    ("openpgp", "D27600012401", 0x83, "12345678", "99999999")])
def test_the_other_applets(module, aid, ref, first, wrong):
    aid = bytes.fromhex(aid)
    with boxed() as d:
        # `tools/modules.py test` names what it built in; without it, all is.
        if module not in os.environ.get("HSM_MODULES", "piv+openpgp").split("+"):
            assert d.send(0, 0xA4, 4, 0, aid)[1] == 0x6A82, "a card that isn't built in"
            return
        d.ok(0, 0xA4, 4, 0, aid)
        assert d.send(0, 0x20, 0, ref, first.encode().ljust(8, b"\xFF"))[1] == 0x6985
        assert d.ask_pins(pad(0, 0x20, 0, ref), ("ENTER P", wrong)) == 0x63C2
        assert d.ask_pins(pad(0, 0x20, 0, ref), ("ENTER P", first)) == 0x9000


def test_the_pin_is_gone_from_memory():
    """All of RAM after a login and a refused one, through QEMU's monitor."""
    path = f"/tmp/hsm-ram-{os.getpid()}"
    with boxed() as d:
        set_up(d)
        d._send(b"A", VERIFY)
        d.reads(ENTER_USER)
        d.type(USER)
        assert USER.encode() in d.memory(0x38000000, 2496 << 10, path), "before ENTER it has to be"
        d.type("\r")
        assert d.after() == b"\x90\0"
        assert d.ask_pins(VERIFY_SO, (ENTER_SO, "57621880ABCDEF02")) == 0x63C4
        ram = d.memory(0x38000000, 2496 << 10, path)
        for pin in (USER.encode(), SO.encode(), SO_BYTES, b"57621880ABCDEF02", bytes.fromhex("57621880ABCDEF02")):
            assert ram.find(pin) < 0, f"{pin} at {ram.find(pin) + 0x38000000:#x}"
