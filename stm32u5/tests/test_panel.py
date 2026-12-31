"""The front panel of "Large" rev C on an emulated board: zeroise, the APPROVE
lights, the backup lock.  Emulated are the switches, lights, screen text and
memory chips, not the parts themselves (docs/STM32U5.md)."""
import struct
import time

import pytest

from device import Dead, Device
import image
from test_emulated import MLDSA, P384, back, check, clean, generate, keys, officer, ready, some_image, update  # noqa: F401

HOLD_S = 10


def arm(d, **more):
    d.button(0)
    d.switches(arm=True, **more)
    d.wait_screen("ZEROISE ARMED")
    time.sleep(0.3)


def hold_to_the_end(d):
    d.button(2)
    d.wait_screen("WIPING ALL KEYS in", 5)
    d.wait_wipe(HOLD_S + 20)


def is_new(d):
    """No key, no PIN, nothing in any memory but what a first start writes."""
    d.select()
    assert d.login() == d.login(so=True) == 0x6982, "a PIN is still set"
    d.initialize()
    assert d.login() == 0x9000
    d.button(1)
    for key in (1, 2):
        assert d.send(0x80, 0x68, key, P384, bytes(48))[1] not in (0x9000, 0x6600)
    public = generate(d, 1, P384)
    check(d, 1, P384, public)
    clean(d)


def test_zeroise_wipes_every_copy_and_the_board_is_new_again():
    with ready() as d:
        generate(d, 1, MLDSA)
        generate(d, 2, P384)
        d.ask(b"G")
        assert all(d.left())
        arm(d)
        assert d.approve_light()[0], "a press would count"
        hold_to_the_end(d)
        d.button(0)
        seen = d.wait_screen("ALL KEYS WIPED")
        assert d.left() == (0, 0, 0, 0), seen
        assert "NOT" not in " ".join(seen)
        time.sleep(1)
        assert d.screen()[0] == "ALL KEYS WIPED", "waits for the switch"
        d.switches()
        d.wait_up()
        is_new(d)


def test_neither_switch_nor_button_does_anything_alone():
    with ready() as d:
        public = generate(d, 1, P384)
        d.button(2)
        time.sleep(HOLD_S + 2)
        d.switches(arm=True)  # and held since before that
        time.sleep(HOLD_S + 2)
        assert d.screen()[0] == "ZEROISE ARMED"
        d.button(0)
        time.sleep(0.3)
        d.button(2)
        d.wait_screen("in 3 s", HOLD_S + 5)
        d.button(0)  # let go
        d.wait_screen("Hold APPROVE")
        d.switches()
        d.wait_screen("HSM ready")
        d.button(1)
        check(d, 1, P384, public)


def test_while_armed_nothing_is_signed_and_a_busy_pc_cannot_stop_it():
    with ready() as d:
        generate(d, 1, P384)
        arm(d)
        d.button(1)
        for _ in range(5):
            assert d.send(0x80, 0x68, 1, P384, bytes(48))[1] == 0x6985
        d.button(0)
        time.sleep(0.3)
        d.button(2)
        sent = 0
        try:
            for _ in range(100_000):
                assert d.send(0x80, 0x68, 1, P384, bytes(48), timeout=HOLD_S + 20)[1] == 0x6985
                sent += 1
        except (Dead, AssertionError):  # W in place of an answer
            pass
        assert sent > 20
        d.wait_screen("ALL KEYS WIPED")
        assert d.left()[:3] == (0, 0, 0)


def test_arming_refuses_a_request_that_waits_for_a_press():
    with ready() as d:
        generate(d, 1, P384)
        d.button(0)
        d._send(b"A", bytes([0x80, 0x68, 1, P384, 0, 0, 48]) + bytes(48) + b"\0\0")
        time.sleep(1)
        d._send(b"T")
        assert d.frame(5)[1][:16] == b"PRESS APPROVE TO"
        d._send(b"I")
        assert struct.unpack("<4I", d.frame(5)[1])[3] & 4, "the light is on"
        d._send(b"P", b"\1")
        got = {k: v for k, v in (d.frame(10), d.frame(10))}
        assert got[b"A"] == b"\x66\x00"
        d.wait_screen("ZEROISE ARMED")


def test_the_light_is_on_only_while_a_press_would_count():
    with ready() as d:
        public = generate(d, 1, P384)
        d.screen()
        d.select()
        d.login()
        time.sleep(1)
        assert d.approve_light() == (False, False), "nothing was waiting"
        d.button(2)  # held since before the request: counts for nothing
        d.screen()
        d._send(b"A", bytes([0x80, 0x68, 1, P384, 0, 0, 48]) + bytes(48) + b"\0\0")
        time.sleep(1)
        lights = lambda: (d._send(b"I"), struct.unpack("<4I", d.frame(5)[1])[3] & 12)[1]
        assert lights() == 0
        d._send(b"B", b"\0")
        d.frame(5)
        time.sleep(0.5)
        assert lights() == 12
        d._send(b"B", b"\2")
        d.frame(5)
        assert d.frame(20)[1][-2:] == b"\x90\x00"
        assert d.approve_light()[0] is False, "approved"
        d.button(0)
        assert d.send(0x80, 0x68, 1, P384, bytes(48))[1] == 0x6600
        assert d.approve_light() == (False, True), "timed out"
        d.button(1)
        check(d, 1, P384, public)


def test_the_backup_lock_freezes_both_chips_and_holds_off_a_wipe():
    with ready() as d:
        one = generate(d, 1, P384)
        d.switches(lock=True)
        d.wait_screen("Backups locked")
        before = d.left()
        two = generate(d, 2, P384)
        after = d.left()
        assert after[0] != before[0] and after[1:3] == before[1:3]
        d.wait_screen("Backups behind")
        assert d.info()["lights"] & 2, "red"
        d.restart()
        back(d)
        check(d, 2, P384, two)
        assert d.left()[1:3] == before[1:3]
        # Armed too: it says why nothing happens, and nothing does.
        d.button(0)
        d.switches(arm=True, lock=True)
        d.wait_screen("Backups locked: turn switch 8 off first")
        d.button(2)
        time.sleep(HOLD_S + 2)
        assert d.screen()[0] == "ZEROISE ARMED" and not d.approve_light()[0]
        # Unlocked, the chips catch up: the main chip's copy may go now.
        d.button(0)
        d.switches()
        time.sleep(3)
        assert d.wait_screen("HSM ready")[1:3] == ["", ""]
        assert not d.info()["lights"] & 2
        d.ask(b"D", b"\2")
        d.restart()
        back(d)
        check(d, 1, P384, one)
        check(d, 2, P384, two)


@pytest.mark.parametrize("fault", ["lock", "no_chip_b"])
def test_a_wipe_that_leaves_a_copy_says_so_and_carries_on_later(fault):
    """The lock goes on, or a chip fails, once the countdown is over.  The
    light chip is dead too, so the lock shows only by the chips' refusal."""
    with ready() as d:
        generate(d, 1, P384)
        d.switches(lock=fault == "lock")  # so that the chips are protected
        time.sleep(0.5)
        d.button(0)
        d.switches(arm=True, no_expander=True, **{fault: True})
        d.wait_screen("Hold APPROVE")
        time.sleep(0.3)
        hold_to_the_end(d)
        d.button(0)
        seen = " ".join(d.wait_screen("WIPE NOT DONE"))
        assert ("Switch 8 off" in seen) == (fault == "lock"), seen
        left = d.left()
        assert 0 < left[0] <= 16, "only the mark on the main chip"
        assert left[2] > 0
        # Without power, and with the arm switch off: still no way round it.
        d._send(b"R")
        d.wait_wipe()
        d.switches(no_expander=True, **{fault: True})
        d.wait_screen("WIPE NOT DONE")
        d.switches()
        d.button(1)
        d.wait_up()
        d.button(0)
        is_new(d)


def test_a_power_cut_in_the_wipe_only_delays_it():
    with ready() as d:
        generate(d, 1, P384)
        arm(d)
        d.cut_after(40)  # the mark is the first two writes at most
        hold_to_the_end(d)
        d.wait_wipe()  # the cut
        d.button(0)
        d.wait_screen("ALL KEYS WIPED")
        assert d.left()[:3] == (0, 0, 0)
        d.switches()
        d.wait_up()
        is_new(d)


def test_what_a_wipe_cannot_reach_is_named():
    with ready() as d:
        arm(d, w72=True)
        hold_to_the_end(d)
        d.button(0)
        assert "W72 NOT wiped" in d.wait_screen("ALL KEYS WIPED")


# ─── The build marker and the debug lights ───────────────────────────────────


def test_two_debug_lights_show_the_checksum_of_the_images_marker(keys):
    with ready() as d:
        public = generate(d, 1, P384)
        assert d.debug_lights() == 0, "no image, so no marker"
        cases = (("00000000", 0), ("01000000", 1), ("00000080", 2), ("00080400", 3), ("12345679", None), ("ffffffff", 0))
        for security, (marker, sum2) in enumerate(cases, 3):
            marker = bytes.fromhex(marker)
            want = image.checksum(marker)
            assert sum2 in (None, want)
            officer(d)
            assert update(d, some_image(security, keys[0], marker=marker)) == 0x9000
            assert d.version == security, "the loader takes any marker"
            assert d.debug_lights() == want << 6, marker.hex()
            back(d)
            check(d, 1, P384, public)
        clean(d)


def test_the_other_debug_lights_say_what_is_wrong(keys):
    with ready() as d:
        officer(d)
        assert update(d, some_image(3, keys[0], marker=b"\1\0\0\0")) == 0x9000
        assert d.debug_lights() == 0x40
        d.switches(no_chip_b=True)
        d.restart()
        d.wait_screen("Backup B fault")
        assert d.debug_lights() == 0x48


def test_the_marker_file(tmp_path, monkeypatch):
    f = tmp_path / "marker"
    monkeypatch.delenv("HSM_MARKER_FILE", raising=False)
    assert image.our_marker() == image.NO_MARKER
    monkeypatch.setenv("HSM_MARKER_FILE", str(f))
    f.write_text("01020304\n")
    assert image.our_marker() == bytes([1, 2, 3, 4])
    for bad in ("", "010203", "0102030405", "secret!!"):
        f.write_text(bad)
        with pytest.raises(SystemExit) as e:
            image.our_marker()
        assert not bad or bad not in str(e.value)
