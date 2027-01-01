"""Family 6, ball version: the firmware with its keys and itself on three
memories that nobody trusts, started by the loader's code, in an emulator.

    cd stm32h7
    cargo build --release -p emu-loader-h7 && cargo build --release -p emu-h7
    python3 -m pytest tests

Needs qemu-system-arm, `cryptography` 47+ and the test boot key (U5_BOOT_KEY).
What this can't show is in docs/STM32H7.md: USB, the chip's own registers, the
real memories and the real SE052F.
"""
import hashlib
import os
import struct
import sys
import time

import pytest

from board import A, B, FLASH, FOR_USB, IMAGE_AT, KEY, SECTOR, STACK, Board, Dead, SecureChip, image, make

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "../../stm32u5/tests"))
from test_emulated import MLDSA, MLKEM1024, P384, P521, RSA2048, back, check, generate, officer, tries, update, wrong  # noqa: E402

if not os.path.exists(KEY + ".seed"):
    pytest.skip("U5_BOOT_KEY not set", allow_module_level=True)

ALL = (FLASH, A, B)
NAMES = ["flash", "A", "B"]
OPEN, ACCEPT = b"OPEN-DEGRADED", b"ACCEPT-STORE-V2"
UP, OPENED, REFUSED = range(3)


@pytest.fixture(scope="module")
def images():
    """The same firmware as security versions 3, 4, 5."""
    return {n: make(n) for n in (3, 4, 5)}


@pytest.fixture
def new(images):
    """Makes boards, and closes them."""
    made = []

    def board(img=3, set_up=True, **k):
        d = Board(images[img] if isinstance(img, int) else img, **k)
        made.append(d)
        if set_up:
            d.select()
            d.initialize()
            back(d)
        return d

    yield board
    for d in made:
        d.close()


def clean(d):
    """It broke no rule of the flash, and never came near the end of its stack."""
    i = d.info()
    assert i["refused"] == 0
    assert i["stack"] < STACK - FOR_USB, i


def status(d):
    """(state, changes lost)"""
    r = d.ok(0x80, 0x54, 0x52, 0)
    return r[0], int.from_bytes(r[2:10], "big")


def whole(d):
    """Flash, A, B are all in use."""
    bits = d.ok(0x80, 0x54, 0x48, 0)[1]
    return not bits & 4, bool(bits & 1), bool(bits & 2)


def again(d):
    d.restart()
    back(d)


# ─── Keys and PINs ───────────────────────────────────────────────────────────


@pytest.mark.parametrize("algorithm", [MLDSA, MLKEM1024, P384, P521, RSA2048])
def test_keys_survive_a_restart_on_three_memories(new, algorithm):
    d = new()
    public = generate(d, 1, algorithm)
    check(d, 1, algorithm, public)
    again(d)
    check(d, 1, algorithm, public)
    assert whole(d) == (True, True, True)
    left = d.left()
    assert min(left) > 4096, left
    clean(d)


def test_the_self_tests_pass_and_the_image_is_signed(new):
    d = new(set_up=False)
    d.select()
    r = d.ok(0x80, 0x54, 0x64, 0)
    assert (r[0], r[1], r[3]) == (1, 1, 1)
    assert (d.version, d.source) == (3, FLASH)


def test_wrong_pins_are_counted_across_restarts(new):
    d = new()
    d.restart()
    d.select()
    for left in (2, 1, 0):
        assert wrong(d) in (0x63C0 | left, 0x6983)
        d.restart()
        d.select()
        assert tries(d) == left
    assert d.login() == 0x6983, "blocked, also for the right one"


def test_a_power_cut_never_gives_a_pin_try_back(new):
    d = new()
    cuts = 0
    for n in range(1, 60, 3):
        again(d)
        d.replug()
        d.select()
        d.cut_after(n)
        try:
            sw = wrong(d)
            d.cut_after(0)
            d.restart()
            d.select()
            assert sw == 0x63C2 and tries(d) == 2, n
            break
        except Dead:
            cuts += 1
            d.select()
            assert tries(d) in (2, 3), n
    assert cuts, "no write was cut"
    clean(d)


@pytest.mark.parametrize("part", range(4))
def test_a_power_cut_while_making_a_key_loses_nothing_else(new, part):
    d = new()
    old = generate(d, 1, P384)
    finished = cuts = 0
    for n in range(1 + part, 600, 8):
        d.cut_after(n)
        key = None
        try:
            key = generate(d, 2, P384)
            d.cut_after(0)
        except Dead:
            cuts += 1
            back(d)
            check(d, 1, P384, old)
            assert whole(d) == (True, True, True)
            continue
        finished += 1
        check(d, 2, P384, key)
        if finished == 2:
            break
    assert finished == 2 and cuts > 3
    clean(d)


# ─── A memory is lost, damaged, or old ───────────────────────────────────────


@pytest.mark.parametrize("lost", ALL, ids=NAMES)
@pytest.mark.parametrize("how", ["gone", "garbage"])
def test_one_lost_memory_costs_nothing(new, lost, how):
    d = new()
    public = generate(d, 1, MLDSA)
    others = [m for m in ALL if m != lost]
    if how == "gone":
        d.faults(lost)
    else:
        d.spoil(lost, firmware=True)
    again(d)
    assert d.source == (A if lost == FLASH else FLASH)
    check(d, 1, MLDSA, public)
    if how == "gone":
        assert [whole(d)[m] for m in others] == [True, True] and not whole(d)[lost]
        # Two good ones are enough for a new key.
        second = generate(d, 2, P384)
        d.faults()
        again(d)
        check(d, 2, P384, second)
    # It is whole again, so now another may go.
    assert whole(d) == (True, True, True)
    d.faults(others[0])
    again(d)
    check(d, 1, MLDSA, public)
    clean(d)


def test_with_one_memory_left_keys_work_and_none_are_made(new):
    d = new()
    public = generate(d, 1, P384)
    for left in ALL:
        d.faults(*[m for m in ALL if m != left])
        again(d)
        check(d, 1, P384, public)
        assert d.send(0x00, 0x46, 2, 0, bytes([0x5F, 0x29, 1, P384]))[1] != 0x9000
        d.faults()
        again(d)
        assert whole(d) == (True, True, True)
    clean(d)


def test_one_old_copy_is_brought_up_to_date(new):
    d = new()
    for m in ALL:
        old = d.content(m)
        public = generate(d, 1 + m, P384)
        d.put_back(m, old)
        again(d)
        check(d, 1 + m, P384, public)
        assert whole(d) == (True, True, True)
    clean(d)


def test_all_old_copies_are_refused_until_the_officer_takes_them(new):
    d = new()
    public = generate(d, 1, P384)
    old = [d.content(m) for m in ALL]
    wrong(d)
    wrong(d)
    d.freeze()
    for m in ALL:
        d.put_back(m, old[m])
    d.restart()
    d.select()
    state, lost = status(d)
    assert state == REFUSED and lost >= 2
    # The user's PIN is no longer asked for: its count would be the old one.
    assert d.login() != 0x9000
    d.button(1)
    assert d.send(0x80, 0x68, 1, P384, bytes(48))[1] != 0x9000
    assert d.send(0x80, 0x54, 0x4F, 0, OPEN)[1] == 0x6982, "needs the SO-PIN"
    assert d.login(so=True) == 0x9000
    d.ok(0x80, 0x54, 0x4F, 0, OPEN)
    d.select()  # everything starts over after this command
    assert status(d) == (OPENED, lost)
    d.button(1)
    assert d.login(so=True) == 0x9000
    assert d.send(0x80, 0x54, 0x53, 0, ACCEPT + struct.pack(">Q", lost + 1))[1] != 0x9000, "the wrong number"
    d.ok(0x80, 0x54, 0x53, 0, ACCEPT + struct.pack(">Q", lost))
    d.select()
    assert status(d) == (UP, 0)
    back(d)
    check(d, 1, P384, public)
    again(d)
    check(d, 1, P384, public)
    clean(d)


def test_another_boards_memories_and_an_absent_secure_chip_open_nothing(new, images):
    d, other = new(), new(number=2)
    public = generate(d, 1, P384)
    d.freeze()
    mine = [d.content(m) for m in ALL]
    for m in ALL:
        d.put_back(m, other.content(m))
    d.restart()
    d.select()
    assert d.login() != 0x9000 and d.login(so=True) != 0x9000
    d.freeze()
    for m in ALL:
        d.put_back(m, mine[m])
    again(d)
    check(d, 1, P384, public)
    # The same memories with another, new secure chip.
    thief = new(set_up=False, chip=SecureChip())
    thief.freeze()
    for m in ALL:
        thief.put_back(m, mine[m])
    thief.restart()
    thief.select()
    assert thief.login() != 0x9000
    thief.chip.close()


# ─── The backup lock ─────────────────────────────────────────────────────────


def test_locked_backups_stay_as_they_are_and_catch_up_afterwards(new):
    d = new()
    generate(d, 1, P384)
    time.sleep(1)
    d.switches(lock=True)
    d.wait_screen("Backups locked")
    before = [d.content(m) for m in (A, B)]
    second = generate(d, 2, P384)
    assert [d.content(m) for m in (A, B)] == before
    d.wait_screen("Backups behind")
    # Still locked after a restart, and the flash alone is up to date.
    again(d)
    check(d, 2, P384, second)
    assert [d.content(m) for m in (A, B)] == before
    d.switches()
    time.sleep(1)
    assert whole(d) == (True, True, True)
    d.faults(FLASH)
    again(d)
    check(d, 2, P384, second)
    clean(d)


# ─── The firmware's own copies ───────────────────────────────────────────────


def firmware(d, m):
    return d.content(m)[IMAGE_AT : 2 * IMAGE_AT].rstrip(b"\xff")


def test_an_update_goes_onto_all_three_and_never_back(new, images):
    d = new()
    public = generate(d, 1, P384)
    assert d.raw(next(image.pieces(images[4])))[1] == 0x6982, "the user PIN is not enough"
    officer(d)
    assert update(d, images[4]) == 0x9000
    assert (d.version, d.source) == (4, FLASH)
    for m in ALL:
        assert firmware(d, m) == images[4].rstrip(b"\xff")
    back(d)
    check(d, 1, P384, public)
    officer(d)
    assert update(d, images[3]) == 0x6985, "older"
    # Somebody writes the old one into all three: it doesn't start any more.
    for m in ALL:
        for at in range(0, len(images[3]), SECTOR):
            d.put(m, IMAGE_AT + at, images[3][at : at + SECTOR])
    with pytest.raises(Dead, match="too old"):
        d.restart()


def test_a_foreign_image_is_not_installed(new, images):
    from cryptography.hazmat.primitives.asymmetric import mldsa

    d = new()
    code = images[4][image.HEADER : -image.END_PART]
    foreign = image.seal(bytes(image.HEADER) + code, mldsa.MLDSA87PrivateKey.generate(), 9, 0x020300)
    officer(d)
    assert update(d, foreign) == 0x9000 and d.version == 3
    for m in ALL:
        assert firmware(d, m) == images[3].rstrip(b"\xff")
    for m in ALL:
        d.put(m, IMAGE_AT + 9 * SECTOR, bytes(SECTOR))
    with pytest.raises(Dead, match="no image"):
        d.restart()


def test_no_update_while_the_backups_are_locked(new, images):
    d = new()
    d.switches(lock=True)
    officer(d)
    assert update(d, images[4]) == 0x6985
    d.switches()
    officer(d)
    assert update(d, images[4]) == 0x9000 and d.version == 4


@pytest.mark.parametrize("part", range(3))
def test_a_power_cut_during_an_install_only_delays_it(new, images, part):
    """A third of the cuts: on backup A, backup B or the flash."""
    img = images[4]
    sectors = -(-len(img) // SECTOR)
    d = new()
    public = generate(d, 1, P384)
    officer(d)
    sent = list(image.pieces(img))
    for apdu in sent[:-1]:
        assert d.raw(apdu)[1] == 0x9000
    # On a backup, a sector is an erase and 8 pages; on the flash, 16.
    backup, flash = 9 * (sectors + 1), 17 * (sectors + 1)
    where = [backup // 3, backup + backup // 2, 2 * backup + flash // 2][part]
    d.cut_after(16 + where)
    assert d.raw(sent[-1])[1] == 0x9000
    d.wait_up()
    d.cut_after(0)
    assert d.version == 4, "cut before or after: it went on with it"
    for m in ALL:
        assert firmware(d, m) == img.rstrip(b"\xff"), NAMES[m]
    d.restart()
    assert (d.version, d.source) == (4, FLASH)
    back(d)
    check(d, 1, P384, public)
    clean(d)


def test_the_daily_check_mends_store_and_firmware(new, images):
    d = new()
    public = generate(d, 1, P384)
    for m in ALL:
        d.put(m, IMAGE_AT + (20 + m) * SECTOR, os.urandom(SECTOR))
    store = d.content(B)
    used = [at for at in range(0, IMAGE_AT, SECTOR) if store[at : at + SECTOR] != b"\xff" * SECTOR]
    for at in used:
        d.put(B, at, bytes(SECTOR))
    # A day in a few minutes, and that in seconds.
    d.haste(100)
    end = time.time() + 100
    good = images[3].rstrip(b"\xff")
    while any(firmware(d, m) != good for m in ALL):
        assert time.time() < end, [firmware(d, m) == good for m in ALL]
        time.sleep(1)
    d.haste(1)
    assert whole(d) == (True, True, True)
    d.faults(FLASH, A)
    again(d)
    check(d, 1, P384, public)
    clean(d)


# ─── Zeroise ─────────────────────────────────────────────────────────────────


def arm(d, **more):
    d.button(0)
    d.switches(arm=True, **more)
    d.wait_screen("ZEROISE ARMED")
    time.sleep(0.3)


def test_zeroise_wipes_every_memory_and_the_secure_chip(new, images):
    d = new()
    generate(d, 1, MLDSA)
    old = [d.content(m) for m in ALL]
    arm(d)
    d.button(2)
    d.wait_screen("WIPING ALL KEYS in", 5)
    d.wait_wipe(30)
    d.button(0)
    seen = d.wait_screen("ALL KEYS WIPED")
    assert "NOT" not in " ".join(seen)
    assert d.left() == (0, 0, 0)
    for m in ALL:
        assert firmware(d, m) == images[3].rstrip(b"\xff")
    d.switches()
    d.wait_up()
    # Copies made before the wipe are of no use to anybody now.
    d.freeze()
    for m in ALL:
        d.put_back(m, old[m])
    d.restart()
    d.select()
    assert d.login() != 0x9000 and d.login(so=True) != 0x9000
    d.button(1)
    assert d.send(0x80, 0x68, 1, MLDSA, b"x")[1] != 0x9000


def test_a_wipe_with_the_backups_locked(new):
    """The keys go at once; the locked copies, which nobody can read any
    more, as soon as the lock is off."""
    d = new()
    generate(d, 1, MLDSA)
    d.switches(lock=True)
    d.wait_screen("Backups locked")
    old = [d.content(m) for m in ALL]
    arm(d, lock=True)
    d.button(2)
    d.wait_screen("WIPING ALL KEYS in", 5)
    time.sleep(2)
    d.button(0)
    assert min(d.left()) > 0, "let go too early"
    d.wait_screen("ZEROISE ARMED")
    time.sleep(0.3)
    d.button(2)
    d.wait_wipe(30)
    d.button(0)
    assert "Switch 8 off" in " ".join(d.wait_screen("KEYS DESTROYED"))
    flash, a, b = d.left()
    assert flash == 0 and a and b
    for m in (A, B):
        assert d.content(m) == old[m], "a locked chip never changes"
    # It isn't forgotten, whatever happens to the power or switch 5.
    d.switches(lock=True)
    d._send(b"R")
    d.wait_wipe(30)
    d.wait_screen("KEYS DESTROYED")
    assert d.left() == (0, a, b)
    # Without another press.
    d.switches(arm=True)
    d.wait_screen("ALL KEYS WIPED")
    assert d.left() == (0, 0, 0)
    d.switches()
    d.wait_up()
    d.select()
    assert d.login() != 0x9000 and d.login(so=True) != 0x9000
    assert d.send(0x80, 0x68, 1, MLDSA, b"x")[1] != 0x9000
    # The copies as they were left, put back: of no use to this very box.
    d.freeze()
    for m in (A, B):
        d.put_back(m, old[m])
    d.restart()
    d.select()
    assert d.login() != 0x9000 and d.login(so=True) != 0x9000
    assert d.send(0x80, 0x68, 1, MLDSA, b"x")[1] != 0x9000


def test_a_wiped_board_is_a_new_board(new):
    d = new()
    generate(d, 1, P384)
    arm(d)
    d.button(2)
    d.wait_wipe(30)
    d.button(0)
    d.wait_screen("ALL KEYS WIPED")
    d.switches()
    d.wait_up()
    d.select()
    d.initialize()
    back(d)
    assert d.send(0x80, 0x68, 1, P384, bytes(48))[1] not in (0x9000, 0x6600)
    public = generate(d, 1, P384)
    again(d)
    check(d, 1, P384, public)
    clean(d)
