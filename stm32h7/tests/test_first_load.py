"""A board's first loader and firmware, put there by tools/python/first_load.py
and `fill-h7`, on the model of the whole board (`whole.py`).

    cd stm32h7
    cargo build --release -p loader-h7 && cargo build --release -p fill-h7 && cargo build --release -p hsm-h7
    python3 -m pytest tests/test_first_load.py

ST's own loader is made up here from its application notes.
"""
import pathlib
import sys

import pytest

from board import BUILD, IMAGE_AT, KEY
from test_whole import make, new, stores, three, up  # noqa: F401
from whole import NEW, Line, images

sys.path.insert(0, str(pathlib.Path(__file__).parent / "../../tools/python"))
import first_load  # noqa: E402

HELPER, LOADER = BUILD / "fill-h7", BUILD / "loader-h7"


@pytest.fixture(scope="module")
def file(three, tmp_path_factory):  # noqa: F811
    p = tmp_path_factory.mktemp("image") / "three"
    p.write_bytes(three)
    return p


def blank(new, **more):  # noqa: F811
    return new(None, boot=True, flash=bytearray(b"\xff" * 0x10000), options=NEW, **more)


class Said(list):
    def __call__(self, text, end=None):
        self.append(text)

    def all(self):
        return "\n".join(self)


def helper(b):
    return first_load.start_helper(Line(b), first_load.flat(HELPER), Said(), 5)


def test_a_new_board(new, three, file):  # noqa: F811
    b, said = blank(new), Said()
    # Whatever the factory's test left behind, also in the firmware's place.
    b.w25.mem[IMAGE_AT + 5000:IMAGE_AT + 9000] = bytes(4000)
    line = Line(b)

    def let_go(_):
        b.boot = False

    line.hook = let_go
    first_load.first_load(line, LOADER, file, HELPER, said)
    assert "TEST key" in said.all() and "Self-tests     passed" in said.all()
    assert "Loader: done, 6 of 6 pieces written" in said.all(), "the last one holds the check value"
    assert b.options[0x268] == 2 and "Code memory: 192 KB" in said.all()
    assert b.w25.mem[IMAGE_AT:IMAGE_AT + len(three)] == three
    assert bytes(b.flash[:0xC000]) == first_load.read_loader(LOADER)
    up(b)


def test_it_writes_nothing_else_and_what_is_there_only_once(new):  # noqa: F811
    b = blank(new)
    b.w25.mem[:] = bytes(range(256)) * (len(b.w25.mem) // 256)
    b.uc.mem_write(0x0800C000, b"\x5a" * 0x4000)
    b.restart()
    before, chips = bytes(b.w25.mem), [bytes(m.mem) for m in (b.a, b.bb)]
    h = helper(b)
    data, page = bytes(range(1, 255)) + bytes(4096 - 254), bytes(8191) + b"x"
    assert h.ask(b"S", 255, data) == (first_load.DONE, b"")
    assert h.ask(b"S", 255, data) == (first_load.SAME, b"")
    assert h.ask(b"L", 5, page) == (first_load.DONE, b"")
    assert h.ask(b"L", 5, page) == (first_load.SAME, b"")
    for command, arg, d in (b"S", 256, data), (b"S", 1 << 20, data), (b"S", 0, data[:-1]), (b"L", 6, page), (b"L", 7, page), (b"X", 0, b""), (b"C", 1 << 21, b""):
        assert h.ask(command, arg, d)[0] == first_load.REFUSED, (command, arg)
    at = IMAGE_AT + 255 * 4096
    assert bytes(b.w25.mem) == before[:at] + data + before[at + 4096:]
    flash = bytes(b.uc.mem_read(0x08000000, 0x10000))
    assert flash[0xA000:] == page + b"\x5a" * 0x4000 and flash[:0xA000] == b"\xff" * 0xA000
    assert [bytes(m.mem) for m in (b.a, b.bb)] == chips


def test_a_bad_line_and_a_bad_flash(new):  # noqa: F811
    b = blank(new)
    h = helper(b)
    data = bytes(4095) + b"x"
    b.typed += b"\xa5\x5a" + b"S" + bytes(900)  # cut short
    assert h.ask(b"S", 3, data)[0] == first_load.DONE
    whole = h.p.write

    def noisy(d, left=[2]):  # noqa: B006
        if left[0]:
            left[0] -= 1
            d = d[:700] + bytes([d[700] ^ 4]) + d[701:]
        whole(d)

    h.p.write = noisy
    assert h.ask(b"S", 4, data)[0] == first_load.DONE
    h.p.write = whole
    assert b.w25.mem[IMAGE_AT + 3 * 4096:IMAGE_AT + 5 * 4096] == data + data
    b.w25.missing = True
    assert first_load.about(h)["flash"] not in first_load.W25Q512
    assert h.ask(b"S", 5, data, timeout=300)[0] == first_load.FAILED
    with pytest.raises(first_load.Problem, match="wasn't taken"):
        first_load.send(h, b"S", data, 4096, "Firmware", Said())


def test_it_goes_on_after_a_cable_was_pulled(new):  # noqa: F811
    b = blank(new)
    helper(b)
    said = Said()
    first_load.start_helper(Line(b), first_load.flat(HELPER), said, 5)
    assert not said, "it still runs: no buttons needed"


def test_what_the_pc_refuses(new, three, file, tmp_path):  # noqa: F811
    def refused(why, loader=LOADER, image=file, b=None):
        with pytest.raises(first_load.Problem, match=why):
            first_load.first_load(Line(b) if b else None, loader, image, HELPER, Said(), 1)

    bad = tmp_path / "bad"
    bad.write_bytes(three[:5000] + bytes([three[5000] ^ 1]) + three[5001:])
    refused("doesn't fit|does not fit", image=bad)
    refused("isn't a firmware image", image=LOADER)
    refused("isn't the loader", loader=BUILD / "hsm-h7")
    other = tmp_path / "loader"
    other.write_bytes(first_load.flat(LOADER)[1].replace(first_load.hashlib.sha384(three[-first_load_end():][:2592]).digest(), bytes(48)))
    refused("doesn't accept the key", loader=other)
    whole = first_load.read_loader(LOADER)
    assert whole == images.loader(LOADER.read_bytes()), "the same as image.py loader makes"
    other.write_bytes(whole)
    assert first_load.read_loader(other) == whole
    other.write_bytes(whole[:30000] + bytes([whole[30000] ^ 1]) + whole[30001:])
    refused("is damaged", loader=other)
    b = new(None)
    b.boot = True
    b.restart()
    b.w25.missing = True
    refused("64 MB flash doesn't answer", b=b)
    assert not b.written


def first_load_end():
    return (2592 + 4627 + 15) // 16 * 16
