"""hsm-flash.py and hsm_health.py, on records made here.  That the firmware
writes the same format is tested in stm32h7/tests/test_health.py."""
import dataclasses
import importlib.util
import json
import pathlib
import struct
import sys
import zlib

import pytest

HERE = pathlib.Path(__file__).parents[1]
sys.path.insert(0, str(HERE))
import hsm_health as hh  # noqa: E402

_spec = importlib.util.spec_from_file_location("hsm_flash", HERE / "hsm-flash.py")
tool = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(tool)

DAY, T0, BOX = 86400, 1_800_000_000, 0xB0C5
WELL = hh.Chip(7, 0, 100, 0, 0, 0, 0, 0, 2, 0, (0,) * 6, 0, 50.0, 60.0, 1)


def page(number, chips=(WELL,) * 3, utc=None, state=0, missed=0, locked=False, notes=(), box=BOX, firmware=3):
    b = bytearray(256)
    struct.pack_into("<4s8I4B", b, 0, b"HLOG", number, T0 + number * DAY if utc is None else utc, number, number * 60,
                     state or number * 10, missed, number, firmware, 1, len(notes), locked, 0)
    for c, k in enumerate(chips):
        struct.pack_into("<4B4I2H6H3HHI", b, 40 + 48 * c, k.state, k.used, k.spare, k.warning, k.pages, k.erases, k.most,
                         k.mean, k.worst, k.bad, *k.events, k.mended, int(k.erase_ms * 10), int(k.slowest_ms * 10), 0, k.since)
    for i, (c, e, s) in enumerate(notes):
        struct.pack_into("<2BH", b, 184 + 4 * i, c, e + 1, s)
    struct.pack_into("<I", b, 248, box)
    struct.pack_into("<I", b, 252, zlib.crc32(b[:252]))
    return bytes(b)


def map_part(number, chip, part, entries, box=BOX):
    b = bytearray(4096)
    struct.pack_into("<4s3I4BI", b, 0, b"HMAP", number, T0 + number * DAY, number * 10, chip, part, 1, 0, box)
    for i, (cycles, extra, role, failures, wrong) in enumerate(entries):
        b[32 + 8 * i:40 + 8 * i] = cycles.to_bytes(3, "little") + struct.pack("<BH2B", extra, role, failures, wrong)
    struct.pack_into("<I", b, 28, zlib.crc32(b[:28] + b[32:]))
    return bytes(b)


def chip_file(pages, maps=(), default=(3, 0, 0, 0, 0), odd={}, box=BOX):
    """A region with pages {number: bytes} and maps; `odd`: {(chip, sector): entry}."""
    b = bytearray(b"\xff" * hh.LOG_BYTES)
    for n, p in pages.items():
        b[n % 512 * 256:n % 512 * 256 + 256] = p
    for n in maps:
        for c in range(3):
            for part in range(3):
                first = part * hh.PER_PART
                entries = [odd.get((c, s), default) for s in range(first, min(first + hh.PER_PART, hh.MAPPED[c]))]
                at = (32 + n % 12 * 9 + c * 3 + part) * 4096
                b[at:at + 4096] = map_part(n, c, part, entries, box)
    assert len(b) == hh.LOG_BYTES
    return bytes(b)


def read(*files):
    return hh.Log.read([f and (lambda at, n, f=f: f[at:at + n]) for f in files])


def changed(chip, **k):
    return tuple(dataclasses.replace(WELL, **k) if c == chip else WELL for c in range(3))


def told(log, chip=None, level=None):
    return " ".join(t for v, c, t in hh.advice(log) if (chip is None or c == chip) and (level is None or v == level))


def image(length=8192, security=3, chip=0x485):
    return (b"HSMU5IMG" + struct.pack("<6I", 3, length, security, 2 << 16 | 3 << 8, 1024, chip)).ljust(length, b"\1")


def test_a_good_box_needs_nothing():
    f = chip_file({n: page(n) for n in range(1, 4)}, [1, 2, 3])
    log = read(f, f, f)
    assert log.newest.number == 3 and log.held == [3, 3, 3] and sorted(log.maps) == [1, 2, 3]
    assert hh.worst(hh.advice(log)) == hh.GOOD
    assert read(None, f, None).newest == log.newest, "one chip is enough"


def test_what_one_copy_lacks_comes_from_another():
    a = chip_file({n: page(n) for n in (1, 2, 4)}, [1])
    torn = bytearray(chip_file({n: page(n) for n in (1, 2, 3, 4)}, [4]))
    torn[4 * 256 + 50] ^= 1
    log = read(a, bytes(torn), None)
    assert [p.number for p in log.history()] == [1, 2, 3, 4] and sorted(log.maps) == [1, 4]
    assert log.held == [4, 3, None]
    assert "records stop at 3" in told(log, 1, hh.PLAN)


def test_a_record_written_while_reading_is_no_fault():
    old, new = chip_file({1: page(1)}, [1]), chip_file({1: page(1), 2: page(2)}, [1, 2])
    asked = []

    def first(at, n):
        asked.append(at)
        return (new if asked.count(at) > 1 else old)[at:at + n]

    log = hh.Log.read([first, lambda at, n: new[at:at + n], None])
    assert log.held == [2, 2, None] and hh.worst(hh.advice(log)) == hh.GOOD


def test_a_map_that_no_page_names_does_not_count():
    log = read(chip_file({1: page(1), 2: page(2)}, [1, 2, 3]), None, None)
    assert log.map()[0] == 2
    with pytest.raises(LookupError):
        log.map(3)


def test_a_chip_of_another_box_is_named_and_left_out():
    ours, other = chip_file({1: page(1)}), chip_file({n: page(n, box=7) for n in range(1, 30)}, box=7)
    log = read(ours, other, ours)
    assert log.newest.number == 1 and log.strangers == [0, 29, 0]
    assert "another box" in told(log, 1, hh.PLAN)


@pytest.mark.parametrize("level, k", [
    (hh.NOW, dict(state=0)),
    (hh.NOW, dict(state=5, warning=hh.READ_ONLY)),
    (hh.PLAN, dict(state=3)),
    (hh.PLAN, dict(used=80, most=400_000)),
    (hh.NOW, dict(used=100, most=500_000, warning=hh.UNRELIABLE)),
    (hh.PLAN, dict(spare=49)),
    (hh.NOW, dict(spare=9, warning=hh.LOW_SPARE)),
    (hh.PLAN, dict(bad=1)),
    (hh.NOW, dict(warning=hh.UNRELIABLE)),
    (hh.NOTE, dict(events=(0, 0, 0, 1, 0, 0))),
    (hh.PLAN, dict(events=(0, 0, 0, 0, 1, 0))),
    (hh.NOTE, dict(events=(0, 0, 0, 0, 0, 1))),
    (hh.NOTE, dict(events=(0, 0, 1, 0, 0, 0))),
])
def test_what_each_sign_leads_to(level, k):
    f = chip_file({1: page(1, changed(1, **k))})
    items = hh.advice(read(f, f, f))
    assert hh.worst(items) == level and {c for _, c, _ in items} == {1}


def test_locked_backups_are_no_fault():
    chips = tuple(dataclasses.replace(WELL, state=7 if c == 0 else 5) for c in range(3))
    new = {1: page(1), 2: page(2, chips, locked=True)}
    log = read(chip_file(new), chip_file({1: page(1)}), chip_file({1: page(1)}))
    assert hh.worst(hh.advice(log)) == hh.NOTE and "switch 8" in told(log, 1)


def test_slower_erasing_is_noticed_before_anything_fails():
    def log(last):
        return read(chip_file({n: page(n, changed(0, erase_ms=50.0 if n < 12 else last)) for n in range(1, 20)}), None, None)
    assert "how wear shows" in told(log(80.0), 0, hh.PLAN)
    assert hh.worst(hh.advice(log(60.0))) == hh.GOOD


def test_pace_and_what_was_not_counted():
    # 100 cycles a day; each change takes 2 erases, and 30 of 190 went uncounted.
    pages = {n: page(n, changed(0, most=100 * n, erases=(n - 1) * 20 - 6 * (n - 1) // 2), missed=(n - 1) * 30 // 19)
             for n in range(1, 20 + 1)}
    log = read(chip_file(pages), None, None)
    assert hh.rate(log, 0) == (100, 19)
    assert hh.years_left(log, 0) == pytest.approx((100_000 - 2000) / 100 / 365.25)
    k, n = log.newest.chips[0], log.newest
    assert hh.uncounted(log, 0) == round(30 * k.erases / (190 - 30)) and n.missed == 30
    assert hh.uncounted(read(chip_file({1: page(1, missed=0)}), None, None), 0) == 0
    few = read(chip_file({n: page(n, changed(0, most=9000 * n)) for n in range(1, 5)}), None, None)
    assert hh.years_left(few, 0) is None, "four days say nothing"


def test_counts_of_a_new_chip_begin_with_it():
    pages = {n: page(n, changed(1, since=1 if n < 5 else 5, most=90 if n < 5 else n)) for n in range(1, 20)}
    log = read(chip_file(pages), None, None)
    assert [p.number for p in log.history(1)][0] == 5 and hh.rate(log, 1)[0] == 1
    assert "begin at record 5" in told(log, 1, hh.NOTE)


def test_plan():
    good = chip_file({1: page(1)}, [1], odd={(1, 256): (70, 0, 0x4000, 0, 0)})
    p = hh.plan_image(image(), read(good, good, good))
    text = " ".join(t for _, t in p.lines)
    assert p.level == hh.GOOD and p.sectors == 2 and p.release == "2.3.0"
    assert "1024-1025 and 256-257" in text and "70 to 71" in text
    # A first install: no records, and only onto the flash.
    p = hh.plan_image(image(), None, chips=(0,), waits=False)
    assert p.level == hh.NOTE and "1024" not in p.lines[0][1]


@pytest.mark.parametrize("img, what, text", [
    (b"\x7fELF" * 2000, {}, "isn't a signed"),
    (image(chip=0x481), {}, "another chip"),
    (image()[:-16], {}, "bytes and the file"),
    (image(2 << 20), {}, "larger"),
    (image(security=2), {}, "older"),
    (image(), dict(locked=True), "switch 8"),
    (image(), dict(chips=changed(2, state=0)), "didn't answer"),
], ids=["not signed", "chip", "length", "size", "old", "locked", "chip away"])
def test_plan_refuses(img, what, text):
    f = chip_file({1: page(1, **what)}, [1])
    p = hh.plan_image(img, read(f, f, f))
    assert p.level == hh.NOW and text in " ".join(t for v, t in p.lines if v == hh.NOW)


def test_plan_knows_sectors_that_failed():
    f = chip_file({1: page(1)}, [1], odd={(0, 1025): (5, 0, 0, 1, 0), (2, 300): (5, 0, 0, 1, 0)})
    log = read(f, f, f)
    bad = [t for v, t in hh.plan_image(image(), log).lines if v == hh.NOW]
    assert len(bad) == 1 and "1025 failed" in bad[0], "300 is not in the way of two sectors"
    assert hh.plan_image(image(), log, waits=False).level == hh.GOOD


# ─── The command line ────────────────────────────────────────────────────────

@pytest.fixture
def files(tmp_path):
    f = chip_file({n: page(n, changed(1, used=85), notes=[(1, hh.WRONG, 300)] if n == 2 else ()) for n in (1, 2)}, [1, 2])
    (tmp_path / "log").write_bytes(f)
    # The same as a whole chip read out.
    (tmp_path / "chip").write_bytes(b"\xff" * hh.FIRST * 4096 + f + bytes(4096))
    (tmp_path / "image").write_bytes(image())
    return tmp_path


def test_commands(files, capsys):
    def run(*a):
        code = tool.main([str(x) for x in a])
        return code, capsys.readouterr().out
    one = ["--flash", files / "chip", "--backup-a", files / "log"]
    code, out = run("health", *one)
    assert code == 3 and "PLAN AHEAD: backup A: 85%" in out and "85%" in out
    code, out = run("health", "--json", *one)
    j = json.loads(out)
    a = j["chips"][1]
    assert code == 3 and a["nvme_smart_health_information_log"]["percentage_used"] == 85
    assert a["ocp_smart_health_information_extended"]["User Data Erase Counts"] == {"maximum": 0, "minimum": 3}
    assert "wrong content at sector 300" in run("history", *one)[1]
    assert run("history", "--last", 1, "--chip", "b", *one)[1].count("\n") == 2
    assert "+0 erases" in run("history", "--last", 1, *one)[1]
    assert run("map", *one)[0] == 0 and "no map 9" in str(pytest.raises(SystemExit, run, "map", "--number", 9, *one).value)
    assert run("map", "--since", 1, *one)[1].count("0 sectors hold") == 3
    assert run("map", "--sector", 5, "--chip", "a", *one)[1].count("backup A") == 2
    assert run("plan", files / "image", *one)[0] == 0
    with pytest.raises(SystemExit, match="neither a chip"):
        run("health", "--flash", files / "image")


class Box:
    """Answers EXTRAS 6D."""

    def __init__(self, *chips):
        self.chips = chips

    def __call__(self, apdu):
        assert apdu[:3] == bytes([0x80, 0x54, 0x6D]) and apdu[4:7] == b"\0\0\6" and len(apdu) == 15
        at, n = int.from_bytes(apdu[7:11], "big"), int.from_bytes(apdu[11:13], "big")
        assert n <= 2048 and at + n <= hh.LOG_BYTES
        f = self.chips[apdu[3]]
        return (f[at:at + n], 0x9000) if f else (b"", 0x6A80)


def test_from_a_box():
    f = chip_file({1: page(1)}, [1])
    log = hh.Log.read(tool.box_copies(Box(f, None, f)))
    assert log.held == [1, None, 1] and log.map()[0] == 1
    with pytest.raises(SystemExit, match="keeps no health records"):
        tool.box_copies(lambda a: (b"", 0x6D00))
