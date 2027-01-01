"""The program outside the chip, changed under the running firmware, on the
model of the whole board (`whole.py`).

    cd stm32h7
    cargo build --release -p loader-h7 && cargo build --release -p hsm-h7
    python3 -m pytest tests/test_inside.py

Whoever holds the 32 MB memory's lines can change it at any time.  What is
not as signed never runs, and no constant from it is used (`inside/`).
"""
import pytest

from test_whole import made, make, new, three, up  # noqa: F401
from whole import CODE, MAIN, NEW, SLOW, SMALL, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE, WINDOW

NO_CODE_MEMORY = 8
LAST_CRUMB = 0x168  # where the firmware notes why it stopped
PIECE, CONSTANT = 0xFA120000, 0xFA120001


def flip(b, at, bit=1):
    b.uc.mem_write(at, bytes([b.uc.mem_read(at, 1)[0] ^ bit]))


def stopped(b, why):
    """It stops with `why`, and starts afresh from the flash."""
    b.run(lambda: b.restarts)
    assert b.restarts == ["itself"] and b.backup.get(LAST_CRUMB) == why, hex(b.backup.get(LAST_CRUMB, 0))
    up(b)


def piece_with(*parts):
    _, about = made(3)
    (n,) = {p for name, (_, p) in about["functions"].items() if all(x in name for x in parts)}
    assert n >= 0, "it is in the core"
    return about["pieces"][n]


@pytest.mark.parametrize("where", ["first", "last"])
def test_a_changed_piece_never_runs(new, three, where):  # noqa: F811
    b = new(three)
    b.run(lambda: b.in_firmware)
    at, _, size = piece_with("5se05x", "13check_version")
    flip(b, at if where == "first" else at + size - 1)
    stopped(b, PIECE)


def test_a_changed_constant_is_not_used(new, three):  # noqa: F811
    _, about = made(3)
    b = new(three)
    b.run(lambda: b.in_firmware)
    for n in range(about["pages"]):
        flip(b, about["cold"] + 1024 * n + n % 1024, 0x80)
    stopped(b, CONSTANT)


def test_changed_while_it_runs(new, three):  # noqa: F811
    """All of it, once the self-tests have passed.  What is inside runs on,
    until it needs something that isn't."""
    b = up(new(three))
    b.uc.mem_write(WINDOW, b"\xfe\xe7" * (len(three) // 2))  # "stay here"
    b.run(lambda: b.restarts)
    assert b.restarts == ["itself"] and b.backup.get(LAST_CRUMB) in (PIECE, CONSTANT)
    up(b)


def test_only_the_code_memory_runs(new, three):  # noqa: F811
    b = up(new(three))
    assert b.allowed[CODE] == UC_PROT_READ | UC_PROT_EXEC and b.guarded()
    for base in SMALL, SLOW, next(x for x in b.blocks if x >> 20 == MAIN >> 20):
        assert b.allowed[base] == UC_PROT_READ | UC_PROT_WRITE, hex(base)
    assert not b.allowed[WINDOW] & (UC_PROT_EXEC | UC_PROT_WRITE)


@pytest.mark.parametrize("word", [NEW[0x268], 0, 0x102, 1])
def test_memory_not_set_up(new, three, word):  # noqa: F811
    """The chip as it comes, 64 KB, check bits still on, and 128 KB."""
    b = new(three, options={0x268: word})
    b.run(b.blinks)
    assert b.blinks() == NO_CODE_MEMORY and not b.in_firmware
