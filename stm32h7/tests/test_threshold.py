"""M-of-N keys on whole emulated ball boards: tools/python/mofn-ca.py and its
Rust part on one side, three or five boxes with the firmware on the other.

Needs what test_outside.py needs, and `cargo build --release` in threshold/pc.
"""
import importlib.util
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor

import pytest

from board import FOR_USB, KEY, ROOT, STACK, Board, make

if not os.path.exists(KEY + ".seed"):
    pytest.skip("U5_BOOT_KEY not set", allow_module_level=True)

_spec = importlib.util.spec_from_file_location("mofn_ca", ROOT / "tools/python/mofn-ca.py")
mofn = importlib.util.module_from_spec(_spec)
sys.modules["mofn_ca"] = mofn
_spec.loader.exec_module(mofn)
ca, x509 = mofn.ca, mofn.ca.x509
from cryptography.hazmat.primitives.asymmetric import ec  # noqa: E402
from cryptography.hazmat.primitives import hashes  # noqa: E402

HOLD = 1          # someone presses APPROVE again and again


def ready(d):
    d.select()
    assert d.login() == 0x9000
    d.button(HOLD)


def set_up(d):
    """Its RSA stock is off: it would take the time of this computer."""
    d.select()
    d.initialize()
    assert d.login(so=True) == 0x9000
    d.button(HOLD)
    d.ok(0x80, 0x54, 0x51, 0, bytes([0]) + (60).to_bytes(4, "big") + bytes(3))
    ready(d)


@pytest.fixture(scope="module")
def boxes():
    """Five set-up boxes."""
    img, made = make(3), []
    for n in range(1, 6):
        made.append(Board(img, number=n))

    with ThreadPoolExecutor(3) as pool:
        list(pool.map(set_up, made))
    yield made
    for d in made:
        d.close()


def hsm(d):
    return ca.Hsm(d.raw)


@pytest.fixture(scope="module")
def key(boxes, tmp_path_factory):
    """A 3-of-5 key on the boxes."""
    said = []
    path = str(tmp_path_factory.mktemp("key") / "lab.mofn")
    k = mofn.make([hsm(d) for d in boxes], 3, "Lab root", path, said.append)
    assert (k.need, k.count, k.name) == (3, 5, "Lab root")
    assert k.code in said[-1]
    for d in boxes:
        assert d.info()["refused"] == 0
    return k


def leaf():
    k = ec.generate_private_key(ec.SECP384R1())
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, "chat.lab")])
    return x509.CertificateSigningRequestBuilder().subject_name(name).sign(k, hashes.SHA384())


def test_three_of_five_boxes_are_a_ca(boxes, key):
    group = mofn.Group(key, [hsm(d) for d in boxes[:3]])
    began = time.time()
    root = ca.root(group, 0, "Lab Root", 365)
    print(f"a root certificate by 3 boxes: {time.time() - began:.1f} s here")
    root.verify_directly_issued_by(root)
    for d in boxes[:3]:
        used = d.info()["stack"]
        print(f"deepest stack: {used} of {STACK} bytes")
        assert used < STACK - FOR_USB
    # The others, after a power cut: what they need is in their stores.
    for d in boxes[2:]:
        d.restart()
        ready(d)
    group = mofn.Group(key, [hsm(d) for d in boxes[2:]])
    assert group.numbers == [3, 4, 5]
    cert = ca.issue(group, 0, root, leaf(), 90)
    cert.verify_directly_issued_by(root)
    crl = ca.revocation_list(group, 0, root, [cert], 30)
    assert crl.is_signature_valid(root.public_key())


def test_a_person_who_says_no(boxes, key):
    """Nobody presses on box 2, so there is no signature."""
    said, d = [], boxes[1]
    group = mofn.Group(key, [hsm(d) for d in boxes[:3]], said.append)
    d.button(0)
    with pytest.raises(SystemExit, match="box 2 of the list: nobody pressed APPROVE"):
        group.sign(0, key.public, b"a message")
    d.button(HOLD)
    assert mofn.code_of(b"a message") in said[0]


def test_two_boxes_are_not_enough(boxes, key):
    with pytest.raises(SystemExit, match="needs 3 of its 5 boxes, and 2 of these"):
        mofn.Group(key, [hsm(d) for d in boxes[:2]])


def test_a_session_ends_with_the_plug_and_without_the_pin(boxes, key):
    d = boxes[0]
    _, slot = key.find(hsm(d))
    d.ok(0x80, 0x54, mofn.SIGN, slot)
    assert len(d.ok(0x80, 0x54, mofn.EXCHANGE, 0)) == 65
    d.replug()
    d.select()
    assert d.send(0x80, 0x54, mofn.EXCHANGE, 0)[1] == 0x6982
    ready(d)
    assert d.send(0x80, 0x54, mofn.EXCHANGE, 0)[1] == 0x66F4


def test_another_key_beside_it_and_a_part_deleted(boxes, key, tmp_path):
    """2 of 3, on boxes that have a part of the other key."""
    three = [hsm(d) for d in boxes[:3]]
    other = mofn.make(three, 2, "Second", str(tmp_path / "two.mofn"), lambda _: None)
    assert other.find(three[0])[1] != key.find(three[0])[1]
    group = mofn.Group(other, three[1:])
    root = ca.root(group, 0, "Second Root", 30)
    root.verify_directly_issued_by(root)
    number, slot = other.find(three[2])
    three[2].command(0x80, 0x54, mofn.DELETE, slot)
    assert other.find(three[2]) is None and key.find(three[2])[0] == 3


def test_a_new_box_takes_the_place_of_a_lost_one(boxes, key):
    """Box 4 is gone.  Boxes 1, 2 and 3 help a new one, which then signs with 1 and 5."""
    with pytest.raises(SystemExit, match="plug in one box that has no part"):
        mofn.replace(key, [hsm(d) for d in boxes])
    boxes.pop(3).close()
    new = Board(make(3), number=6)
    boxes.append(new)
    set_up(new)
    with pytest.raises(SystemExit, match="3 of the key's other boxes have to help, and 2"):
        mofn.replace(key, [hsm(d) for d in boxes[:2] + [new]])
    with pytest.raises(SystemExit, match="--lost: one of 4, 5"):
        mofn.replace(key, [hsm(d) for d in boxes[:3] + [new]])

    # Nobody presses on a helper: no part for the new box.
    boxes[1].button(0)
    with pytest.raises(SystemExit, match="nobody pressed APPROVE"):
        mofn.replace(key, [hsm(d) for d in boxes], say=lambda _: None)
    boxes[1].button(HOLD)
    assert key.find(hsm(new)) is None

    said, began = [], time.time()
    assert mofn.replace(key, [hsm(d) for d in boxes], say=said.append) == 4
    print(f"a new box: {time.time() - began:.1f} s here, deepest stack {new.info()['stack']} and "
          f"{boxes[0].info()['stack']} of {STACK} bytes")
    assert max(d.info()["stack"] for d in boxes) < STACK - FOR_USB
    assert "the new box and boxes 1,2,3" in said[0]
    new.restart()
    ready(new)
    group = mofn.Group(key, [hsm(d) for d in (boxes[0], new, boxes[3])])
    assert group.numbers == [1, 4, 5]
    root = ca.root(group, 0, "Lab Root", 365)
    root.verify_directly_issued_by(root)
    assert root.public_key().public_bytes_raw() == key.public
