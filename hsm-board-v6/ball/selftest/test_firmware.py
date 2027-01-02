#!/usr/bin/env python3
"""Runs the finished selftest-HSM6B.bin and selftest-HSM6.bin on pretend boards
(emu/board.py), good and with one fault at a time, and looks at the lights an
operator would see.

    pip install unicorn
    python3 test_firmware.py            all, on every processor
    python3 test_firmware.py good w72   only these
    python3 test_firmware.py HSM6 good  only on the 100-leg board
"""
import multiprocessing
import os
import re
import sys
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
import selftest  # noqa: E402

sys.path.insert(0, os.path.join(HERE, "emu"))
try:
    import board
except ImportError:
    sys.exit("Run first: pip install unicorn")

src = open(os.path.join(HERE, "core/src/list.rs"), encoding="utf-8").read()
LIST = [(n, int(l)) for n, l in re.findall(r'^    \w+ "([^"]+)" (\d) "', src, re.M)]
LIGHT = dict(LIST)
assert len(LIST) == 26


KIND = "HSM6B"


def Board(**k):
    return board.Board(**{"board": KIND, **k})


def results(b):
    """Wait for the next report: {name: (word, why)} and the verdict."""
    b.heard()
    b.log = ""
    return report(b)


def report(b):
    b.run(lambda: re.search(rb"\nRESULT (FAIL|PASS|TODO\s+DO.*)\r\n", b.uart.out), 90)
    text = b.heard()
    got = {}
    for l in text.split("\n"):
        w = l.strip().split(" ", 2)
        if w[0] in ("PASS", "FAIL", "SKIP"):
            got[w[1]] = (w[0], w[2] if len(w) > 2 else "")
    assert list(got) == [n for n, _ in LIST], list(got)
    return got, re.search(r"RESULT (\w+)", text)[1]


def ask_report(b):
    b.say("RS\r")
    return results(b)


def watch(b, seconds=4):
    """What the lights do: sets of states of the eight, the main one and
    APPROVE, and the screens that came by."""
    eight, main, approve, screens = [0, 0], set(), set(), []
    end = b.us + int(seconds * 1e6)
    while b.us < end:
        now = b.us
        b.run(lambda: b.us > now + 40_000, 5)
        eight[0] |= b.lights()
        eight[1] |= ~b.lights() & 0xFF
        main.add(b.lamp())
        approve.add(b.approve_lit())
        if b.screen.text() not in screens:
            screens.append(b.screen.text())
    say = {(1, 0): "on", (1, 1): "blinks", (0, 1): "off"}
    return [say[eight[0] >> i & 1, eight[1] >> i & 1] for i in range(8)], main, approve, screens


def wait(b, s):
    end = b.us + int(s * 1e6)
    b.run(lambda: b.us > end, s + 5)


def until_screen(b, *words):
    b.run(lambda: list(words) == [w for w in b.screen.text() if w][:len(words)], 30)


def press(b, seconds=0.3):
    b.ok = True
    wait(b, seconds)
    b.ok = False
    wait(b, 0.3)


def key(b, k):
    b.keys = {k}
    wait(b, 0.2)
    b.keys = set()
    wait(b, 0.1)


KEYS = [(w, r) for w in ("1A", "1B", "2A", "2B", "3A") for r in "1234"]


def hands(b, stop=None):
    """An operator who does what the screen says."""
    words = lambda: [w for w in b.screen.text() if w]
    for _ in range(40):
        wait(b, 0.3)
        w = " ".join(words())
        if stop and w.startswith(stop):
            return
        if "LIGHTS OK?" in w or w in ("WHITE",):
            press(b)
        elif w.startswith("PRESS ALL 20"):
            for k in KEYS:
                key(b, k)
        elif w.startswith("PRESS APPROVE"):
            press(b)
        elif w.startswith("SWITCH"):
            for i in map(int, re.findall(r"\d", w)):
                was = b.switch[i - 1]
                for v in (not was, was):
                    b.switch[i - 1] = v
                    wait(b, 0.3)
        elif w.startswith("SET SWITCH"):
            b.switch[4], b.switch[5], b.switch[7] = False, True, False
        elif w.startswith("OPEN AND"):
            b.case = True
            wait(b, 0.3)
            b.case = False
        elif w.startswith("BOTH USB"):
            b.say("RS\r")
            computer(b)
        elif w == "PRESS RESET":
            b.restart("button")
            report(b)
        elif w.startswith("UNPLUG"):
            b.unplug(10)
            report(b)
        elif w == "ALL PASSED":
            return
        else:
            raise AssertionError("the screen says " + w)
    raise AssertionError("never ends")


def computer(b, fast=True):
    """A PC has set up the other port, at high speed.  USB itself isn't
    emulated, so this writes where the program keeps that."""
    b.other[0x40040808] = 0 if fast else 2
    b.uc.mem_write(board.symbol(KIND, "usb", "CONFIGURED"), b"\1")


# ─── Scenarios ───────────────────────────────────────────────────────────────


def expect(b, fails, seen=None):
    """These tests fail, each with its group's light blinking, the rest of
    the lights tell the truth, and the screen names the failures."""
    got, v = seen or report(b)
    bad = {n for n, (w, _) in got.items() if w == "FAIL"}
    assert bad == set(fails), f"{ {n: got[n] for n in bad} }, expected {fails}"
    assert v == ("FAIL" if fails else "TODO")
    lights, main, _, screens = watch(b, 1.5 + 3 * len(fails))
    groups = {LIGHT[n] for n in fails}
    for i, l in enumerate(lights):
        passed = all(got[n][0] == "PASS" for n, g in LIST if g == i)
        assert l == ("blinks" if i in groups else "on" if passed else "off"), (i, l)
    if fails:
        assert main == {"red"}, main
        assert all(s[0] == "FAILED:" for s in screens) and len(screens) == len(fails), screens
    return got


def good():
    """All by hand, from the first plug to ALL PASSED, and it stays that way."""
    b = Board()
    got, v = report(b)
    assert v == "TODO" and not any(w == "FAIL" for w, _ in got.values()), got
    _, main, approve, screens = watch(b, 5.5)
    assert approve == {True, False}, "the light by APPROVE blinks when it's their turn"
    assert ["WHITE"] in screens and main == {"green", "red", "off"}
    hands(b)
    lights, main, approve, screens = watch(b)
    assert lights == ["on"] * 8 and main == {"green"} and approve == {False}, (lights, main, approve)
    assert screens == [["", "ALL PASSED", "", ""]]
    got, v = ask_report(b)
    assert v == "PASS" and all(w == "PASS" for w, _ in got.values()), got
    # Plugged in again, it still knows.
    b.unplug(60)
    got, v = report(b)
    assert v == "PASS", got
    # The PC's program reads the same from what the board said.
    w = selftest.Watch(show=lambda t: None)
    w.feed(b.all.encode())
    assert w.result == "PASS" and set(w.got) == set(LIGHT) and not w.ask, (w.result, w.got)
    # "Start over" is for the next board, or after a repair.
    b.say("NW\r")
    assert results(b)[1] == "TODO"


def march():
    """The whole outside memory, every cell, without the emulator's short cut."""
    b = Board(skip_march=False)
    got, _ = report(b)
    assert got["big-ram"][0] == "PASS"


def march_bad():
    """One dead bit near the end of the outside memory."""
    from unicorn import UC_HOOK_MEM_READ
    b = Board(skip_march=False)
    at = 0x90700040 if KIND == "HSM6" else 0x91F00040
    b.run(lambda: b.xspi[1].open, 30)
    # A cell that doesn't keep what is written.
    b.uc.hook_add(UC_HOOK_MEM_READ, lambda uc, _, a, *__: uc.mem_write(at, b"\x00") and None, begin=at, end=at + 7)
    got, v = report(b)
    assert v == "FAIL" and got["big-ram"][0] == "FAIL" and f"{at & 0xFFFFFFF:07X}" in got["big-ram"][1].upper(), got["big-ram"]


def plug():
    """The test plug in place of the key board."""
    b = Board()
    report(b)
    hands(b, "PRESS ALL")
    b.plug = True
    until_screen(b, "TAKE OUT")
    b.plug = False
    wait(b, 0.5)
    assert b.screen.text()[0] == "SWITCH", b.screen.text()


def plug_first():
    """The test plug is in from the start, as in the factory."""
    b = Board(plug=True)
    got, v = report(b)
    assert v == "TODO" and got["keys"][0] != "FAIL", got["keys"]
    until_screen(b, "TAKE OUT")
    b.plug = False
    wait(b, 0.5)
    hands(b, "SWITCH")
    got, _ = ask_report(b)
    assert got["keys"][0] == "PASS" and got["lights-seen"][0] == "PASS", got


def says_no():
    """The operator holds APPROVE: a light didn't work."""
    b = Board()
    report(b)
    press(b, 2.6)
    expect(b, ["lights-seen"], ask_report(b))
    b.unplug(20)
    got, _ = report(b)
    assert got["lights-seen"][0] == "FAIL", "it remembers"


def no_ram():
    b = Board()
    b.ram.missing = True
    got = expect(b, ["big-ram"])
    assert ("no answer" if KIND == "HSM6" else "1.8 V") in got["big-ram"][1]


def no_flash():
    b = Board()
    b.w25.missing = True
    expect(b, ["flash-64mb"])


def no_backup_a():
    b = Board()
    b.a.missing = True
    got, _ = s = report(b)
    assert got["backup-a"][0] == "FAIL" and got["backup-b"][0] == "PASS"
    assert watch(b, 2)[0][3] == "blinks"


def no_backup_b():
    b = Board()
    b.bb.missing = True
    got, _ = report(b)
    assert got["backup-b"][0] == "FAIL" and got["backup-a"][0] == "PASS"
    assert watch(b, 2)[0][3] == "blinks"


def lock_open():
    """The lock wire is broken, so the backup chips never feel it."""
    b = Board()
    b.stuck["BK_W"] = 1
    got, _ = report(b)
    assert got["backup-lock"][0] == "FAIL", got["backup-lock"]


def no_se():
    b = Board(no_se=True)
    expect(b, ["se052f"])


def w72():
    b = Board()
    b.nxp.missing = True
    expect(b, ["w72"])


def w72_off():
    """DIP switch 6 off is no fault."""
    b = Board()
    b.switch[5] = False
    got, v = report(b)
    assert v == "TODO" and got["w72"][0] == "SKIP", got["w72"]


def no_light_chip():
    b = Board(unplug_lights=True)
    got, _ = report(b)
    assert got["light-chip"][0] == "FAIL"
    assert watch(b, 2)[1] == {"red", "off"}, "main light blinks red: ignore the eight"


def no_screen():
    """Every board has one, so a missing one is a fault like any other."""
    b = Board(no_screen=True)
    got, v = report(b)
    assert got["screen"] == ("FAIL", "no screen answers") and v == "FAIL", got["screen"]
    lights, main, approve, _ = watch(b, 2)
    assert lights == ["on"] * 6 + ["blinks", "off"] and main == {"red"} and approve == {False}, (lights, main)


def wrong_program():
    """The other board's self-test: it says so and tests nothing."""
    b = Board(built={"HSM6": "HSM6B", "HSM6B": "HSM6"}[KIND])
    got, v = report(b)
    assert v == "FAIL" and "other board" in got["core-supply"][1], got
    assert {w for n, (w, _) in got.items() if n != "core-supply"} == {"SKIP"}, got
    _, main, _, screens = watch(b, 2)
    assert main == {"red"} and screens == [["WRONG TEST", "", "LOAD THE", "OTHER ONE"]], (main, screens)


def no_crystal():
    """Runs on with its inside clock and says so."""
    b = Board(no_hse=True)
    got, _ = report(b)
    assert got["main-crystal"][0] == "FAIL", got
    assert watch(b, 2)[0][0] == "blinks"


def no_time_crystal():
    b = Board(no_lse=True)
    got, _ = report(b)
    assert got["time-crystal"][0] == "FAIL", got
    assert watch(b, 2)[0][0] == "blinks"


def low_supply():
    b = Board()
    b.adc = 1800  # the reference looks bigger when the supply is low
    expect(b, ["supply"])


def dead_random():
    b = Board(no_rng=True)
    got, _ = report(b)
    assert got["random"][0] == "FAIL", got["random"]


def no_cell():
    """The coin cell is missing: after ten seconds the clock has forgotten."""
    b = Board()
    report(b)
    hands(b, "UNPLUG")
    b.cell = False
    b.unplug(10)
    got, v = report(b)
    assert got["coin-cell"][0] == "FAIL" and v == "FAIL", got["coin-cell"]


def hang():
    """The program gets stuck in a test: the watchdog restarts it, the
    report names that test, and the rest still runs."""
    b = Board()
    b.run(lambda: b"PASS backup-lock" in b.uart.out and b.tamp.v.get(0x100 + 4 * 17), 30)
    stuck = LIST[b.tamp.v[0x100 + 4 * 17] - 1][0]
    b.fed -= 11_000_000
    b.run(lambda: b.restarts, 5)
    expect(b, [stuck])


def key_stuck():
    """Shows before anybody presses one."""
    b = Board(keys={("2A", "3")})
    expect(b, ["keys"])


def holds_data():
    """A chip that already holds somebody's data isn't written."""
    b = Board()
    b.a.page(0x3FFE00)[:] = b"customer" * 64
    got, _ = report(b)
    assert got["backup-a"][0] == "FAIL", got["backup-a"]
    assert bytes(b.a.page(0x3FFE00)) == b"customer" * 64
    b.say("WD\r")
    got, _ = results(b)
    assert got["backup-a"][0] == "PASS", got["backup-a"]


def slow_usb():
    b = Board()
    report(b)
    b.say("RS\r")
    computer(b, fast=False)
    wait(b, 1)
    got, _ = ask_report(b)
    assert got["pc-usb"][0] != "PASS" and got["serial-usb"][0] == "PASS"


ALL = [f for n, f in list(globals().items()) if callable(f) and getattr(f, "__module__", "") == __name__
       and n not in "results report ask_report watch wait until_screen press key hands computer expect Board one".split()]
for k in ("HSM6", "HSM6B"):
    assert os.path.exists(os.path.join(HERE, f"selftest-{k}.bin")), "build it first: ./build.sh"


def one(job):
    global KIND
    KIND, f = job
    try:
        f()
        return f"{KIND:5} {f.__name__}", None
    except (Exception, KeyboardInterrupt):  # noqa: BLE001
        return f"{KIND:5} {f.__name__}", traceback.format_exc()


if __name__ == "__main__":
    names = [a for a in sys.argv[1:] if a[:4] != "HSM6"]
    kinds = [a for a in sys.argv[1:] if a[:4] == "HSM6"] or ["HSM6", "HSM6B"]
    want = [(k, f) for k in kinds for f in ALL if not names or f.__name__ in names]
    # The long ones first.
    want.sort(key=lambda j: "march" not in j[1].__name__)
    bad = 0
    with multiprocessing.Pool() as p:
        for name, e in p.imap_unordered(one, want):
            print("FAIL" if e else "ok  ", name, flush=True)
            if e:
                bad += 1
                print(e)
    print(f"{len(want) - bad} of {len(want)} passed")
    sys.exit(bool(bad))
