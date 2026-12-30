"""sign-release.py against a release made by tools/release.sh.

Set RELEASE to that folder, and PICOTOOL to a picotool that can sign.
"""
import json
import os
import pathlib
import subprocess
import sys

import pytest

pytest.importorskip("cryptography", minversion="47")

TOOLS = pathlib.Path(__file__).parents[2]
RELEASE = os.environ.get("RELEASE")
pytestmark = pytest.mark.skipif(not (RELEASE and os.environ.get("PICOTOOL")), reason="RELEASE or PICOTOOL not set")


def tool(*args):
    r = subprocess.run([sys.executable, TOOLS / "sign-release.py", *map(str, args)], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def sign(board, key, out, release=None, *more):
    return tool("sign", "--release", release or RELEASE, "--board", board, "--key", key, "--out", out, *more)


@pytest.fixture
def board(tmp_path):
    assert tool("new-board", "b1", "--out", tmp_path / "b1")[0] == 0
    return tmp_path / "b1"


def test_both_keys_sign_and_no_other(board, tmp_path):
    for slot, name in ((0, "working"), (1, "spare")):
        code, text = sign(board / "board.json", board / f"key{slot}.pem", tmp_path / "out")
        assert code == 0 and name in text and "TEST" not in text, text
    assert (board / "key0.pem").stat().st_mode & 0o77 == 0
    assert tool("new-board", "b2", "--out", tmp_path / "b2")[0] == 0
    code, text = sign(board / "board.json", tmp_path / "b2" / "key0.pem", tmp_path / "no")
    assert code != 0 and "REFUSED" in text
    assert not (tmp_path / "no").exists()
    # Nothing secret, and no file that turns secure boot on, is left behind.
    assert all(p.suffix == ".uf2" or p.name.startswith("SHA256SUMS") for p in (tmp_path / "out").iterdir())


def test_test_boards_are_marked(tmp_path):
    assert tool("new-board", "t", "--test", "--out", tmp_path / "t")[0] == 0
    code, text = sign(tmp_path / "t" / "board.json", tmp_path / "t" / "key0.pem", tmp_path / "out")
    assert code == 0 and "TEST ONLY" in text
    assert all("TEST-ONLY" in p.name for p in (tmp_path / "out").iterdir())


def test_an_owners_board_never_has_the_test_key(board, tmp_path):
    b = json.loads((board / "board.json").read_text())
    shared = json.loads((TOOLS / "test-board.json").read_text())["bootkeys"][0]
    for keys in ([b["bootkeys"][0], shared], b["bootkeys"][:1], [b["bootkeys"][0]] * 2):
        (tmp_path / "x.json").write_text(json.dumps({**b, "bootkeys": keys}))
        assert sign(tmp_path / "x.json", board / "key0.pem", tmp_path / "no")[0] != 0


def test_a_changed_release_is_refused(board, tmp_path):
    bad = tmp_path / "rel"
    bad.mkdir()
    for f in pathlib.Path(RELEASE).iterdir():
        (bad / f.name).write_bytes(f.read_bytes())
    elf = next(bad.glob("*.elf"))
    data = bytearray(elf.read_bytes())
    data[0x9000] ^= 1
    elf.write_bytes(data)
    args = board / "board.json", board / "key0.pem", tmp_path / "no"
    assert "SHA256SUMS" in sign(*args, bad)[1]
    # Even with matching checksums, the self-check signature does not fit.
    import hashlib
    sums = bad / "SHA256SUMS"
    sums.write_text("".join(f"{hashlib.sha256((bad / n).read_bytes()).hexdigest()}  {n}\n"
                            for n in (l.split()[1] for l in sums.read_text().splitlines())))
    assert "does NOT match" in sign(*args, bad)[1]
    assert "another key" in sign(*args, RELEASE, "--release-key", "00" * 32)[1]
