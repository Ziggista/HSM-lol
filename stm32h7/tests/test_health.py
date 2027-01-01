"""The health records of the three memories (docs/STORAGE_HEALTH.md): written
by the firmware on an emulated board, read by the PC's tool.

    python3 -m pytest tests/test_health.py      (built as for test_outside.py)
"""
import os
import pathlib
import sys
import time

import pytest

from board import A, B, FLASH, IMAGE_AT, KEY, SECTOR, Dead, make
from test_outside import ALL, NAMES, P384, again, arm, back, check, clean, generate, images, new, officer, update  # noqa: F401

if not os.path.exists(KEY + ".seed"):
    pytest.skip("U5_BOOT_KEY not set", allow_module_level=True)

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "tools/python"))
import hsm_health as hh  # noqa: E402
import importlib.util  # noqa: E402

_spec = importlib.util.spec_from_file_location("hsm_flash", pathlib.Path(hh.__file__).with_name("hsm-flash.py"))
tool = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(tool)

WELL = hh.ANSWERS | hh.STORE_OK | hh.FIRMWARE_OK


def record(d):
    """Have it look at everything now, as `RP` does."""
    d.ok(0x80, 0x54, 0x48, 1)


def asked(d):
    """Over USB, as the tool asks."""
    return hh.Log.read(tool.box_copies(d.raw))


def log(d):
    """Read off the chips: much faster here."""
    copies = [region(d, m) for m in ALL]
    return hh.Log.read([lambda at, n, c=c: c[at : at + n] for c in copies])


def region(d, m):
    return d.content(m)[hh.FIRST * SECTOR : (hh.FIRST + hh.SECTORS) * SECTOR]


def states(log):
    return [k.state for k in log.newest.chips]


def test_it_records_by_itself_and_the_same_on_all_three(new, tmp_path):
    d = new()
    # No RSA stock: it writes when it likes, and the map would be behind.
    officer(d)
    d.ok(0x80, 0x54, 0x51, 0, bytes([0]) + (60).to_bytes(4, "big") + bytes(3))
    back(d)
    public = generate(d, 1, P384)
    d.haste(100)
    end = time.time() + 60
    while not log(d).newest:
        assert time.time() < end, "nothing was recorded"
        time.sleep(1)
    d.haste(1)
    x = asked(d)
    assert x.pages == log(d).pages
    assert x.held == [1, 1, 1] and states(x) == [WELL] * 3
    assert hh.worst(hh.advice(x)) < hh.PLAN
    copies = [region(d, m) for m in ALL]
    assert copies[0] == copies[1] == copies[2]
    # From a chip that was read out, alone.
    (tmp_path / "a.bin").write_bytes(d.content(A))
    alone = hh.Log.read([None, hh.dump(tmp_path / "a.bin"), None])
    assert alone.pages == x.pages and alone.map() == x.map()
    _, m = x.map()
    store = d.content(FLASH)
    for c in ALL:
        kinds = [e.role >> 12 for e in m[c]]
        assert set(kinds[256:512]) <= {4, 9} and kinds[256] == 4 and kinds[628] == 6 and kinds[660] == 7
        # What the map calls free is blank, and the other way round.
        places = [s for s in (*range(256), *range(768, 1024))]
        free = [s for s in places if kinds[s] == 0]
        blank = [s for s in places if store[s * SECTOR :][:SECTOR] == b"\xff" * SECTOR]
        assert free == blank
    # Making a store and a key wore something.
    assert all(k.most > 0 and k.erases > 0 for k in x.newest.chips)
    check(d, 1, P384, public)
    clean(d)


@pytest.mark.parametrize("lost", ALL, ids=NAMES)
def test_a_lost_memory_is_told_and_its_history_comes_back(new, lost):
    d = new()
    record(d)
    d.faults(lost)
    again(d)
    record(d)
    x = asked(d)
    assert x.newest.chips[lost].state & hh.ANSWERS == 0 and not x.held[lost]
    assert any(v == hh.NOW and c == lost for v, c, _ in hh.advice(x))
    cycles = x.newest.chips[lost].most
    # It comes back as it was.
    d.faults()
    again(d)
    record(d)
    x = log(d)
    assert states(x) == [WELL] * 3 and len(set(x.held)) == 1
    assert x.newest.chips[lost].since == 1 and x.newest.chips[lost].most >= cycles
    numbers = [p.number for p in hh.Log.read([None] * lost + [lambda at, n: region(d, lost)[at : at + n]]).history()]
    assert numbers == list(range(1, x.newest.number + 1)), "what it missed was filled in"
    clean(d)


def test_a_new_chip_starts_its_own_counts(new):
    d = new()
    record(d)
    first = log(d).newest.number
    d.freeze()
    old = d.content(B)
    d.put_back(B, b"\xff" * IMAGE_AT + old[IMAGE_AT : 2 * IMAGE_AT] + b"\xff" * (len(old) - 2 * IMAGE_AT))
    again(d)
    record(d)
    x = log(d)
    k = x.newest.chips
    assert [c.since for c in k] == [1, 1, x.newest.number] and x.newest.number > first
    assert len(set(x.held)) == 1 and region(d, B) == region(d, FLASH)
    assert any(c == B and "new to the box" in t for _, c, t in hh.advice(x))


def test_locked_backups_keep_their_records_and_catch_up(new):
    d = new()
    record(d)
    old = [region(d, m) for m in (A, B)]
    d.switches(lock=True)
    time.sleep(1)
    record(d)
    record(d)
    assert [region(d, m) for m in (A, B)] == old
    x = log(d)
    assert x.newest.locked and x.held[FLASH] > x.held[A] == x.held[B]
    assert hh.worst(hh.advice(x)) < hh.PLAN
    d.switches()
    time.sleep(1)
    record(d)
    x = log(d)
    assert len(set(x.held)) == 1 and not x.newest.locked and len({region(d, m) for m in ALL}) == 1
    clean(d)


def test_power_cuts_while_it_records_lose_no_history(new):
    d = new()
    public = generate(d, 1, P384)
    record(d)
    for cut in (1, 2, 20, 100, 300, 460, 484, 490):
        before = log(d).pages
        d.cut_after(cut)
        try:
            record(d)
            d.cut_after(0)  # it lay behind the end
            d.restart()
        except Dead:
            pass
        back(d)
        after = log(d)
        assert before.items() <= after.pages.items(), f"cut at {cut}"
        # What the cut left half done is made good.
        record(d)
        x = log(d)
        assert len(set(x.held)) == 1 and states(x) == [WELL] * 3 and hh.worst(hh.advice(x)) < hh.PLAN
    assert x.newest.starts > 5
    assert len({region(d, m) for m in ALL}) == 1
    check(d, 1, P384, public)
    clean(d)


def test_an_update_goes_as_planned(new, images):
    d = new()
    record(d)
    before = log(d)
    plan = hh.plan_image(images[4], before)
    assert plan.level == hh.NOTE and plan.security == 4, plan.lines  # no way back
    assert hh.plan_image(images[3], before).level == hh.GOOD
    officer(d)
    assert update(d, images[4]) == 0x9000
    back(d)
    record(d)
    x = log(d)
    assert x.newest.firmware == 4 and states(x) == [WELL] * 3
    assert hh.plan_image(images[3], x).level == hh.NOW


def test_damage_shows_up_where_it_was(new):
    d = new()
    record(d)
    d.put(A, IMAGE_AT + 20 * SECTOR, os.urandom(SECTOR))
    d.haste(100)
    end = time.time() + 90
    while not (k := (x := log(d)).newest.chips[A]).events[hh.WRONG]:
        assert time.time() < end, "nobody noticed"
        time.sleep(1)
    d.haste(1)
    assert (A, hh.WRONG, 256 + 20) in x.newest.notes and x.map()[1][A][276].wrong == 1


def test_a_wipe_takes_the_records_too(new):
    d = new()
    record(d)
    arm(d)
    d.button(2)
    d.wait_wipe(30)
    d.button(0)
    d.wait_screen("ALL KEYS WIPED")
    for m in ALL:
        assert region(d, m) == b"\xff" * hh.LOG_BYTES
    d.switches()
    d.wait_up()
    d.select()
    d.initialize()
    back(d)
    record(d)
    assert log(d).newest.number == 1
