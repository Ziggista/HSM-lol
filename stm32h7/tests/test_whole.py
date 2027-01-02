"""The loader and the firmware as they go into the chip, on a model of the
whole family 6 ball board (`whole.py`).

    cd stm32h7
    cargo build --release -p loader-h7 && cargo build --release -p hsm-h7
    python3 -m pytest tests/test_whole.py

What the firmware does with keys is tested in test_outside.py, which has a
host; here it is the drivers, the pins and the start.  The model has no USB.
"""
import datetime
import functools
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

import pytest
from cryptography import x509

from board import BUILD, FOR_USB, IMAGE_AT, KEY, STACK
from whole import CLOSED, Board

if not os.path.exists(KEY + ".seed"):
    pytest.skip("U5_BOOT_KEY not set", allow_module_level=True)

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "tools/python"))
import hsm_health as hh  # noqa: E402

NO_IMAGE, TOO_OLD, NOT_SET_UP, NO_WORKING_MEMORY, DAMAGED = 1, 2, 4, 6, 7
STORE = slice(2 << 20, 4 << 20)
USER, SO = "64A21F", "57621880ABCDEF01"
STATUS_LOCK, ALL_BLOCKS = 0x80, 0x1C


@functools.lru_cache
def made(security):
    """The image, and what `inside.py` says about it."""
    with tempfile.TemporaryDirectory() as t:
        out = t + "/image"
        cmd = [sys.executable, str(pathlib.Path(__file__).parent / "../image.py"), "make", str(BUILD / "hsm-h7"), out]
        subprocess.run(cmd + ["--key", KEY, "--security", str(security), "--release", "2.3.0"], check=True, stdout=subprocess.DEVNULL)
        return pathlib.Path(out).read_bytes(), json.loads(pathlib.Path(out + ".json").read_text())


def make(security):
    return made(security)[0]


def address(*parts):
    """Where the function with all of these in its name runs, and its first
    bytes."""
    image, about = made(3)
    names = about["functions"]
    plain = subprocess.run(["c++filt"], input="\n".join(names), check=True, capture_output=True, text=True).stdout
    (found,) = [n for n, p in zip(names, plain.splitlines()) if all(x in p for x in parts)]
    at, piece = names[found]
    there = at - about["base"] if piece < 0 else about["pieces"][piece][0] - about["window"] + at - about["pieces"][piece][1]
    return at, image[there:there + 16]


def linked(*parts, program):
    """The same for a program that runs where it was linked."""
    names = subprocess.run(["nm", "-C", str(BUILD / program)], check=True, capture_output=True, text=True).stdout
    (found,) = [x for x in names.splitlines() if all(p in x for p in parts)]
    return int(found.split()[0], 16) & ~1


@pytest.fixture(scope="module")
def three():
    return make(3)


@pytest.fixture
def new():
    made = []

    def board(*a, **k):
        made.append(Board(*a, **k))
        return made[-1]

    yield board
    for b in made:
        b.close()


def up(b):
    """Until it has looked at itself and says that it is ready."""
    b.run(lambda: b.in_firmware and b.screen.text()[:1] == ["HSM ready"])
    return b


def reads(b, text):
    b.run(lambda: text in b.screen.text())


def stores(b):
    """Which memories hold a key store."""
    return [any(x != 0xFF for x in m.mem[STORE]) for m in (b.w25, b.a, b.bb)]


def spoil(m):
    m.mem[IMAGE_AT + 300_000] ^= 1


def test_first_start(new, three):
    b = up(new(three))
    assert b.screen.text() == ["HSM ready", "", "", "USB clock fault"]
    assert b.light() == "green" and not b.restarts
    assert stores(b) == [True] * 3
    # On one line, until the firmware has switched the other three on.
    assert b.w25.quad and b.w25.by_one >= len(three) > b.w25.by_four
    # And again, from what it left behind.
    b.restart()
    up(b)
    assert b.w25.by_four > len(three)
    assert not b.screen.text()[1]


def test_starts_from_either_backup(new, three):
    b = new(three)
    spoil(b.w25)
    up(b)
    assert b.light() == "green"
    spoil(b.a)
    b.restart()
    up(b)
    spoil(b.bb)
    b.restart()
    b.run(b.blinks)
    assert b.blinks() == NO_IMAGE and not b.in_firmware


def test_flash_does_not_answer(new, three):
    b = new(three)
    up(b)
    b.w25.missing = True
    b.restart()
    b.run(lambda: b.in_firmware and "Flash fault" in b.screen.text())
    b.run(b.tca.lights)


def test_backup_does_not_answer(new, three):
    b = up(new(three))
    b.a.missing = True
    b.restart()
    reads(b, "Backup A fault")


def test_an_older_image_is_refused(new, three):
    b = up(new(make(4)))
    for m in (b.w25, b.a, b.bb):
        m.mem[IMAGE_AT:IMAGE_AT + len(three)] = three
    b.restart()
    b.run(b.blinks)
    assert b.blinks() == TOO_OLD and not b.in_firmware


def test_working_memory_does_not_answer(new, three):
    b = new(three)
    b.aps.missing = True
    b.run(b.blinks)
    assert b.blinks() == NO_WORKING_MEMORY


def test_closed_chip(new, three):
    """Everything set: the loader is hidden, and opening the case resets."""
    b = up(new(three, options=CLOSED))
    assert b.sbs.level == 3
    b.case = True
    b.run(lambda: b.restarts)
    assert b.restarts == ["itself"]
    b.case = False
    up(b)


@pytest.mark.parametrize("left_out", [0x208, 0x218, 0x230])
def test_half_closed_chip_is_refused(new, three, left_out):
    options = {**CLOSED, left_out: {0x208: 0xB4 << 24, 0x218: 0xFF, 0x230: 0}[left_out]}
    b = new(three, options=options)
    b.run(b.blinks)
    assert b.blinks() == NOT_SET_UP


def test_backup_lock_switch(new, three):
    b = up(new(three))
    assert not b.a.status | b.bb.status
    b.switch[8] = True
    reads(b, "Backups locked")
    for m in (b.a, b.bb):
        assert m.status & (STATUS_LOCK | ALL_BLOCKS) == STATUS_LOCK | ALL_BLOCKS
    b.switch[8] = False
    b.run(lambda: not (b.a.status | b.bb.status) & ALL_BLOCKS)
    b.run(lambda: "Backups locked" not in b.screen.text())


def test_wipe_at_the_panel(new, three):
    b = up(new(three))
    b.switch[5] = True
    reads(b, "ZEROISE ARMED")
    reads(b, "Hold APPROVE to")
    b.run(lambda: b.drive("A", 12) == 1)  # the lights at the buttons
    b.ok = True
    since = b.us
    b.run(lambda: b.restarts)
    assert b.us - since > 9_900_000
    b.ok = False
    # It reads 4 MB of each backup.
    b.quick = address("board::Memory as", "SpiPort", "transfer")
    b.restart()
    b.run(lambda: "ALL KEYS WIPED" in b.screen.text(), limit_s=600, real_s=600)
    assert stores(b) == [False] * 3
    for m in (b.w25, b.a, b.bb):
        assert m.mem[IMAGE_AT:IMAGE_AT + len(three)] == three
    b.switch[5] = False
    up(b)


def test_wipe_with_the_backups_locked(new, three):
    b = up(new(three))
    b.switch[8] = True
    reads(b, "Backups locked")
    store = [bytes(m.mem) for m in (b.a, b.bb)]
    b.switch[5] = True
    reads(b, "Hold APPROVE to")
    b.run(lambda: b.drive("A", 12) == 1)
    b.ok = True
    b.run(lambda: b.restarts)
    b.ok = False
    b.quick = address("board::Memory as", "SpiPort", "transfer")
    b.restart()
    b.run(lambda: "KEYS DESTROYED" in b.screen.text(), limit_s=600, real_s=600)
    assert b.screen.text()[1:] == ["A B", "Switch 8 off", "to erase copies"] and b.light() == "red"
    assert stores(b) == [False, True, True]
    assert [bytes(m.mem) for m in (b.a, b.bb)] == store, "a locked chip never changes"
    b.switch[8] = False
    b.run(lambda: "ALL KEYS WIPED" in b.screen.text(), limit_s=600, real_s=600)
    assert stores(b) == [False] * 3


def test_secure_chip_does_not_answer(new, three):
    b = up(new(three))
    b.units[0x40005800].chips.clear()
    saved = b.start

    def start(why):
        saved(why)
        b.units[0x40005800].chips.clear()

    b.start = start
    b.restart()
    b.run(lambda: b.in_firmware and b.screen.on)
    assert b.screen.text()[0] == "KEY STORE FAULT" and b.light() == "red"


@pytest.mark.parametrize("fault", [{"no_rng": True}, {"rng_version": 0x41}, {"rng_forgets": 0x10}])
def test_noise_source_fails(new, three, fault):
    """As on the other boards: no keys without noise, so it starts again and
    again, and leaves why.  Noise that isn't the certified kind is none: another
    version of the source, or a setting that didn't take."""
    b = new(three, **fault)
    b.run(lambda: len(b.restarts) == 2)
    assert 0x57440003 in b.backup.values()
    assert not b.written


def test_hardware_aes_gives_a_wrong_answer(new, three):
    """It makes the storage key, so there is none."""
    b = new(three, bad_aes=True)
    b.run(lambda: b.in_firmware and b.screen.on)
    assert b.screen.text()[0] == "KEY STORE FAULT" and b.light() == "red"
    assert not any(stores(b))


@pytest.mark.parametrize("at", ["code", 47_000, (48 << 10) - 1])
def test_a_damaged_loader_stops(new, three, at):
    """One bit of it: in code that runs later, in the empty part, and in the
    checksum itself."""
    b = new(three)
    if at == "code":
        at = linked("start::hand_over", program="loader-h7") - 0x08000000 + 8
    b.flash[at] ^= 1
    b.start("power")
    b.run(b.blinks)
    assert b.blinks() == DAMAGED and not b.in_firmware


def set_up(b):
    """PINs at the keys, and the officer logged in."""
    b.typed += b"SU 5\r"
    for title, pin in ("NEW SO PIN", SO), ("REPEAT SO PIN", SO), ("NEW USER PIN", USER), ("REPEAT USER PIN", USER):
        b.run(lambda: title in b.screen.text())
        b.press(pin + "\r")
    b.run(lambda: b.said.endswith(b"OK\r\n> "))
    b.typed += b"LI OFFICER\r"
    b.run(lambda: "ENTER SO PIN" in b.screen.text())
    b.press(SO + "\r")
    b.run(lambda: b.said.endswith(b"officer> "))


def test_set_up_from_the_serial_port_and_the_keys(new, three):
    b = up(new(three))
    hl = b.say("HL")
    assert "64 MB flash    holds a full copy" in hl and "Backup lock    off" in hl and "answers" in hl
    set_up(b)
    assert SO.encode() not in b.said and USER.encode() not in b.said


def test_an_mldsa_87_key_from_the_serial_port(new, three):
    """The command line's own stack under that of the largest key."""
    b = up(new(three))
    set_up(b)
    b.typed += b"LI USER\r"
    b.run(lambda: "ENTER USER PIN" in b.screen.text())
    b.press(USER + "\r")
    b.run(lambda: b.said.endswith(b"user+officer> "))
    at = len(b.said)
    b.typed += b"GK 1 ML-DSA-87\r"
    b.run(lambda: b.restarts or b.said[at:].endswith(b"> "))
    assert not b.restarts and b"\r\nOK\r\n" in b.said[at:], b.said[at:]
    assert "ML-DSA-87" in b.say("LK")
    print(f"deepest stack: {b.stack_used()} of {STACK} bytes")
    assert b.stack_used() < STACK - FOR_USB


def test_usb_fits_on_top_of_every_command():
    """The model has no USB, so this reads the program: the most that USB's
    task takes of the stack with all it calls by name."""
    text = subprocess.run(["arm-none-eabi-objdump", "-d", "--no-show-raw-insn", str(BUILD / "hsm-h7")], check=True, capture_output=True, text=True).stdout
    frame, calls, name = {}, {}, None
    for line in text.splitlines():
        if m := re.match(r"[0-9a-f]+ <(.+)>:$", line):
            name = m[1]
            frame[name], calls[name] = 0, set()
        elif m := re.search(r"\tsub(?:\.w|w)?\tsp, (?:sp, )?#(\d+)", line):
            frame[name] += int(m[1])
        elif m := re.search(r"\t(?:push|stmdb\tsp!|vpush)\S*\s.*\{(.+)\}", line):
            for r in m[1].split(", "):
                first, _, last = r.partition("-")
                n = int(last[1:]) - int(first[1:]) + 1 if last else 1
                frame[name] += n * (8 if r[0] == "d" else 4)
        elif m := re.search(r"\tb(?:l|\.w|\.n)?\t[0-9a-f]+ <([^+>]+)>", line):
            calls[name].add(m[1])
    deepest = {}

    def depth(f, above=()):
        if f not in deepest:
            deepest[f] = frame[f] + max((depth(c, (*above, f)) for c in calls[f] if c in frame and c not in above and c != f), default=0)
        return deepest[f]

    (task,) = [f for f in frame if "usb_side_task" in f and "TaskStorage" in f and "4poll" in f]
    assert "join" in " ".join(calls[task]), "the task no longer polls USB by a call"
    used = depth(task)
    print(f"USB: {used} bytes")
    # As much again for what this can't see: the frames that the processor
    # makes, the interrupts above this one, calls by pointer.
    assert 1024 < used and 2 * used < FOR_USB


def test_the_clock_runs_on_without_power(new, three):
    b = up(new(three))
    b.typed += b"CK 2027-01-31 13:05\r"
    b.run(lambda: b.drive("A", 12) == 1)
    b.ok = True
    b.run(lambda: b"OK\r\n" in b.said)
    b.ok = False
    assert b.calendar[0] == datetime.datetime(2027, 1, 31, 13, 5)
    b.us += 86_400_000_000
    b.restart()
    b.said = b""
    up(b)
    assert "2027-02-01 13:05" in b.say("CK")


def test_health_records(new, three):
    """The drivers measure, and ask the backups what they corrected."""
    # It reads 4 MB of each backup.
    b = up(new(three, quick=address("board::Memory as", "SpiPort", "transfer")))
    assert "not recorded yet" in b.say("HL")
    set_up(b)
    b.a.ailing[hh.FIRST] = 0x08  # one bit, put right
    # By itself it takes minutes, one sector at a time.
    b.say("RP", limit_s=600, real_s=300)
    log = hh.Log.read([lambda at, n, m=m: bytes(m.mem[hh.FIRST * 4096 + at:][:n]) for m in (b.w25, b.a, b.bb)])
    flash, a, bb = log.newest.chips
    assert log.held == [1, 1, 1] and [k.state & 3 for k in log.newest.chips] == [3, 3, 3]
    assert 45 <= flash.erase_ms <= 60 and flash.slowest_ms <= 60, "45 ms in this model"
    assert a.events[hh.ONE_BIT] > 0 and not any(bb.events) and not any(flash.events)
    assert log.map()[1][1][hh.FIRST].extra > 0
    hl = b.say("HL")
    assert "Wear 64 MB flash 0% of its life used, 0 bad places" in hl and "REPLACE" not in hl


# ─── The W72 ─────────────────────────────────────────────────────────────────

W72_PIN = "975310"


def types(b, title, pin):
    b.run(lambda: title in b.screen.text())
    b.press(pin + "\r")


def ask(b, command, *pins, approve=False, **k):
    """One command, with what it wants typed on the keys or approved."""
    at = len(b.said)
    b.typed += command.encode() + b"\r"
    for title, pin in pins:
        types(b, title, pin)
    if approve:
        b.run(lambda: b.drive("A", 12) == 1)
        b.ok = True
        b.run(lambda: b.drive("A", 12) != 1)
        b.ok = False
    b.run(lambda: b.restarts or b.said[at:].endswith(b"> "), **k)
    assert not b.restarts, b.backup
    return b.said[at:].decode().replace("\r\n", "\n")


def good(b, command, *pins, **k):
    out = ask(b, command, *pins, **k)
    assert "\nOK\n" in out, out
    return out


@pytest.fixture
def with_w72(new, three):
    """A new box, its W72 tied to it and with a PIN, and switch 7 on."""
    b = new(three)
    w = b.fit_w72()
    b.switch[6] = True
    up(b)
    assert not w.frames and not b.restarts
    set_up(b)
    assert "isn't tied to a box yet" in good(b, "WS")
    w.close_life_cycle()
    good(b, "WP", approve=True)
    assert "tied to this box" in good(b, "WS")
    b.switch[7] = True
    good(b, "NP", ("NEW W72 PIN", W72_PIN), ("REPEAT W72 PIN", W72_PIN))
    good(b, "LO")
    return b


def test_an_issuing_ca_in_the_w72(with_w72, three):
    """The real programs of both chips, from the key to a signed request,
    after a restart, and after a wipe."""
    b = with_w72
    b.run(lambda: "PIN is for W72" in b.screen.text())
    assert "wrong PIN" in ask(b, "LI USER", ("ENTER W72 PIN", USER))
    good(b, "LI USER", ("ENTER W72 PIN", W72_PIN))
    started = b.us, b.faults["window"]
    out = good(b, "GK 2", approve=True)
    assert "NOT be backed up" in out
    print(f"a key: {(b.us - started[0]) / 1e6:.1f} s, {b.faults['window'] - started[1]} pieces")
    assert "ML-DSA-87 in W72" in good(b, "LK")
    started = b.us, b.faults["window"]
    out = good(b, 'MR 2 "CN=Issuing 1"', approve=True)
    print(f"a request: {(b.us - started[0]) / 1e6:.1f} s, {b.faults['window'] - started[1]} pieces")
    pem = out[out.index("-----BEGIN"):out.index("-----END CERTIFICATE REQUEST-----") + 33]
    assert x509.load_pem_x509_csr(pem.encode()).is_signature_valid
    print(f"deepest stack: {b.stack_used()} of {STACK} bytes")
    assert b.stack_used() < STACK - FOR_USB

    b.restart()
    b.restarts.clear()
    b.said = b""
    up(b)
    good(b, "LI USER", ("ENTER W72 PIN", W72_PIN))
    good(b, 'MR 2 "CN=Issuing 1"', approve=True)
    # The main chip's PIN opens none of it.
    b.switch[7] = False
    ask(b, "LI USER", ("ENTER USER PIN", USER))
    assert "switch 7" in ask(b, 'MR 2 "CN=X"')


def test_without_power_nothing_feeds_the_w72(with_w72):
    b = with_w72
    b.switch[6] = False
    b.run(lambda: "W72 has no power" in b.screen.text())
    assert "off (switch 6)" in ask(b, "WS")
    end = b.us + 2_000_000
    b.run(lambda: b.us > end)
    b.switch[6] = True
    b.run(lambda: "W72 has no power" not in b.screen.text())
    assert "tied to this box" in good(b, "WS")


def test_a_wipe_reaches_the_w72(with_w72, three):
    b = with_w72
    good(b, "LI USER", ("ENTER W72 PIN", W72_PIN))
    good(b, "GK 2", approve=True)
    b.switch[5] = True
    reads(b, "Hold APPROVE to")
    b.run(lambda: b.drive("A", 12) == 1)
    b.ok = True
    b.run(lambda: b.restarts)
    b.ok = False
    b.quick = address("board::Memory as", "SpiPort", "transfer")
    b.restart()
    b.run(lambda: "ALL KEYS WIPED" in b.screen.text(), limit_s=600, real_s=600)
    b.switch[5] = b.switch[7] = False
    b.restart()
    b.restarts.clear()
    b.said = b""
    up(b)
    set_up(b)
    assert "isn't tied to a box yet" in good(b, "WS")
