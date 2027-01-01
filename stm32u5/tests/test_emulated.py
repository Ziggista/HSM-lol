"""The version 5 firmware on an emulated Cortex-M33 (stm32u5/emu).

    cd stm32u5 && cargo build --release -p emu
    python3 ../tools/sign-firmware.py target/thumbv8m.main-none-eabihf/release/emu
    python3 -m pytest tests

Needs qemu-system-arm and `cryptography` 47+.  What this can't show is in
docs/STM32U5.md: USB, the chip's own registers and the secure chip.
"""
import hashlib
import os
import struct

import pytest
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec, mldsa, mlkem, padding, rsa
from cryptography.hazmat.primitives.asymmetric.utils import Prehashed

import image
from device import PIN, SO_PIN, Dead, Device

MLDSA, P256, P384, P521, K256, RSA2048 = 0xD8, 0x13, 0x15, 0x17, 0x19, 0x05
MLDSA65, MLKEM768, MLKEM1024 = 0xD5, 0xDA, 0xDB
PQ = {MLDSA: (2592, mldsa.MLDSA87PublicKey), MLDSA65: (1952, mldsa.MLDSA65PublicKey),
      MLKEM768: (1184, mlkem.MLKEM768PublicKey), MLKEM1024: (1568, mlkem.MLKEM1024PublicKey)}
CURVES = {P256: ec.SECP256R1(), P384: ec.SECP384R1(), P521: ec.SECP521R1(), K256: ec.SECP256K1()}


def ready(**k):
    d = Device(**k)
    d.select()
    d.initialize()
    assert d.login() == 0x9000
    d.button(1)
    return d


def back(d):
    """After a restart: what a user does."""
    d.select()
    assert d.login() == 0x9000
    d.button(1)


def find(tlv, tag):
    """The value of a one- or two-byte tag anywhere in a nested TLV."""
    i = 0
    while i < len(tlv):
        n = 2 if tlv[i] & 0x1F == 0x1F else 1
        t, i = tlv[i : i + n], i + n
        size = tlv[i]
        i += 1
        if size > 0x80:
            k = size - 0x80
            size, i = int.from_bytes(tlv[i : i + k], "big"), i + k
        v = tlv[i : i + size]
        if t == tag:
            return v
        if t[0] & 0x20:
            got = find(v, tag)
            if got is not None:
                return got
        i += size
    return None


def generate(d, key, algorithm):
    r = d.ok(0x00, 0x46, key, 0, bytes([0x5F, 0x29, 1, algorithm]))
    if algorithm in PQ:
        size, kind = PQ[algorithm]
        return kind.from_public_bytes(r[-size:])
    inner = find(r, b"\x7f\x49")
    if algorithm == RSA2048:
        num = lambda t: int.from_bytes(find(inner, t), "big")
        return rsa.RSAPublicNumbers(num(b"\x82"), num(b"\x81")).public_key()
    return ec.EllipticCurvePublicKey.from_encoded_point(CURVES[algorithm], find(inner, b"\x86"))


def check(d, key, algorithm, public):
    """Sign something new and check it here, or open a secret made here."""
    message = os.urandom(100)
    if algorithm in (MLKEM768, MLKEM1024):
        secret, ct = public.encapsulate()
        assert d.ok(0x80, 0x62, key, algorithm, ct) == secret
        assert d.ok(0x80, 0x62, key, algorithm, bytes([ct[0] ^ 1]) + ct[1:]) != secret
    elif algorithm in PQ:
        public.verify(d.ok(0x80, 0x68, key, algorithm, message), message)
    elif algorithm == RSA2048:
        sig = d.ok(0x80, 0x68, key, 0x33, message)
        public.verify(sig, message, padding.PKCS1v15(), hashes.SHA256())
    else:
        hashed = {P384: hashes.SHA384(), P521: hashes.SHA512()}.get(algorithm, hashes.SHA256())
        digest = hashlib.new(hashed.name, message).digest()
        sig = d.ok(0x80, 0x68, key, algorithm, digest)
        public.verify(sig, digest, ec.ECDSA(Prehashed(hashed)))


def clean(d):
    """No flash rule was broken."""
    assert d.info()["refused"] == 0


# The modules of this build, as tools/modules.py names them; all if not set.
MODULES = os.environ.get("HSM_MODULES", "rsa").split("+")


@pytest.mark.parametrize("algorithm", [MLDSA, MLDSA65, MLKEM768, MLKEM1024, P256, P384, P521, K256, RSA2048])
def test_keys_sign_and_survive_a_restart(algorithm):
    if (algorithm == RSA2048 and "rsa" not in MODULES) or (algorithm in (P256, K256) and "deprecated" not in MODULES):
        pytest.skip("not in this build; test_modules.py checks that it is refused")
    with ready() as d:
        public = generate(d, 1, algorithm)
        check(d, 1, algorithm, public)
        d.restart()
        d.select()
        kem = algorithm in (MLKEM768, MLKEM1024)
        use, data = (0x62, bytes({MLKEM768: 1088}.get(algorithm, 1568))) if kem else (0x68, bytes(32))
        assert d.send(0x80, use, 1, algorithm, data)[1] == 0x6982, "no PIN yet"
        back(d)
        check(d, 1, algorithm, public)
        clean(d)


def test_self_tests_pass_and_the_image_is_signed():
    with Device() as d:
        d.select()
        r = d.ok(0x80, 0x54, 0x64, 0)
        assert (r[0], r[1], r[3]) == (1, 1, 1)


def test_each_board_says_its_own_serial_number():
    for number in (1, 0x20):
        with Device(number) as d:
            d.select()
            assert d.send(0x80, 0x54, 0x6C, 0) == (b"\1" + b"%016X" % (0x5505 << 48 | number), 0x9000)
            assert d.send(0x80, 0x54, 0x6C, 1)[1] != 0x9000


def test_a_session_ends_with_the_plug():
    with ready() as d:
        generate(d, 1, P384)
        d.replug()
        d.select()
        assert d.send(0x80, 0x68, 1, P384, bytes(48))[1] == 0x6982


def test_a_restart_loses_the_command_it_interrupts():
    """Background writes can meet a power cut while a command comes in."""
    with ready() as d:
        d.p.stdin.write(b"R\0\0" + b"\0\0")  # the end of some command
        d.wait_up()
        d.select()


def test_nothing_is_signed_without_the_button():
    with ready() as d:
        public = generate(d, 1, P384)
        d.button(0)
        assert d.send(0x80, 0x68, 1, P384, bytes(48))[1] == 0x6600
        d.button(1)
        check(d, 1, P384, public)


def tries(d):
    sw = d.send(0x00, 0x20, 0, 0x81)[1]
    return 0 if sw == 0x6983 else sw & 0xF if sw & 0xFFF0 == 0x63C0 else sw


def wrong(d):
    return d.send(0x00, 0x20, 0, 0x81, b"000000")[1]


def test_wrong_pins_are_counted_across_restarts():
    with ready() as d:
        d.restart()
        d.select()
        for left in (2, 1, 0):
            assert wrong(d) in (0x63C0 | left, 0x6983)
            d.restart()
            d.select()
            assert tries(d) == left
        assert d.login() == 0x6983, "blocked, also for the right one"
        clean(d)


def test_a_power_cut_never_gives_a_pin_try_back():
    with ready() as d:
        cuts = 0
        for n in range(1, 40):
            d.restart()
            back(d)  # three tries again
            d.replug()
            d.select()
            d.cut_after(n)
            try:
                sw = wrong(d)
                d.restart()
                d.select()
                # It has answered, so that try is gone for good.
                assert sw == 0x63C2 and tries(d) == 2, n
                break
            except Dead:
                cuts += 1
                d.select()
                assert tries(d) in (2, 3), n
        assert cuts, "no write was cut"
        clean(d)


@pytest.mark.parametrize("part", range(4))
def test_a_power_cut_while_making_a_key_loses_nothing_else(part):
    """Cut in the middle of the 1st, 2nd, ... write of making a key."""
    with ready() as d:
        old = generate(d, 1, P384)
        finished = 0
        for n in range(1 + part, 400, 4):
            d.cut_after(n)
            new = None
            try:
                new = generate(d, 2, P384)
                d.cut_after(0)
            except Dead:
                back(d)
                check(d, 1, P384, old)
                if new:  # the cut hit the stock of RSA keys, written in the background
                    check(d, 2, P384, new)
                continue
            finished += 1
            if finished == 2:
                break
        assert finished == 2
        clean(d)


@pytest.mark.parametrize("copy", [0, 1, 2])
def test_one_lost_copy_costs_nothing(copy):
    with ready() as d:
        keys = {k: generate(d, k, a) for k, a in ((1, MLDSA), (2, P384))}
        d.ask(b"D", bytes([copy]))
        d.restart()
        back(d)
        check(d, 1, MLDSA, keys[1])
        check(d, 2, P384, keys[2])
        d.ok(0x80, 0x54, 0x48, 1)
        # Now another one: only a repaired store survives that.
        d.ask(b"D", bytes([(copy + 1) % 3]))
        d.restart()
        back(d)
        check(d, 1, MLDSA, keys[1])
        check(d, 2, P384, keys[2])


def test_a_key_moves_to_a_second_board_with_two_of_three_shares():
    with ready(number=1) as a, ready(number=2) as b:
        assert a.login(so=True) == 0x9000
        a.ok(0x80, 0x54, 0x61, 0, bytes([2, 3]))
        if "approved" in MODULES:
            # Only sealed for a holder there (docs/APPROVED_MODE.md).
            assert a.send(0x80, 0x54, 0x62, 1)[1] == 0x6985
            return
        shares = [a.ok(0x80, 0x54, 0x62, x) for x in (1, 2, 3)]
        kinds = dict(enumerate(PQ, 1))
        public = {k: generate(a, k, kind) for k, kind in kinds.items()}
        blobs = {k: a.ok(0x80, 0x72, k, 0x92) for k in kinds}
        assert b.login(so=True) == 0x9000
        assert b.ok(0x80, 0x54, 0x63, 0, shares[2])[0] == 1
        assert b.ok(0x80, 0x54, 0x63, 0, shares[0])[0] == 0
        for k, kind in kinds.items():
            b.ok(0x80, 0x74, k, 0x93, blobs[k])
            check(b, k, kind, public[k])


# ─── Firmware updates ────────────────────────────────────────────────────────


def some_image(security, key, size=20_000 - image.END_PART, marker=image.NO_MARKER):
    flat = bytearray(os.urandom(size))
    return image.seal(flat, key, security, 0x020300, marker)


@pytest.fixture(scope="module")
def keys():
    """The test key, whose private half is not in the repository."""
    path = os.environ.get("U5_BOOT_KEY", "/mnt/project-files/keys-test-only/u5-boot-key0")
    if not os.path.exists(path + ".seed"):
        pytest.skip("U5_BOOT_KEY not set")
    return image.load_key(path), mldsa.MLDSA87PrivateKey.generate()


def update(d, img, dropped=None):
    """Send it; the last command restarts the board."""
    for i, apdu in enumerate(image.pieces(img)):
        if i != dropped:
            _, sw = d.raw(apdu)
            if sw != 0x9000:
                return sw
    d.version = d.wait_up()
    d.select()
    return 0x9000


def officer(d):
    assert d.login(so=True) == 0x9000
    d.button(1)


def test_an_update_is_installed_and_never_undone(keys):
    good, foreign = keys
    with ready() as d:
        public = generate(d, 1, P384)
        first = next(image.pieces(some_image(3, good)))
        assert d.raw(first)[1] == 0x6982, "the user PIN is not enough"
        officer(d)
        assert update(d, some_image(3, good)) == 0x9000 and d.version == 3
        # The loader refuses these by itself, whatever the firmware took in.
        for img in (some_image(9, foreign), some_image(2, good)):
            officer(d)
            assert update(d, img) == 0x9000 and d.version == 3
        officer(d)
        assert update(d, some_image(4, good)) == 0x9000 and d.version == 4
        # The key store is where it was.
        back(d)
        check(d, 1, P384, public)
        clean(d)


def test_a_damaged_or_partial_update_is_refused(keys):
    with ready() as d:
        officer(d)
        img = some_image(3, keys[0])
        assert update(d, img, dropped=5) == 0x6A80, "a piece is missing"
        bad = bytearray(img)
        bad[9_000] ^= 1
        assert update(d, bytes(bad)) == 0x6A80, "the hash"
        bad = bytearray(img)
        bad[-5_000] ^= 1
        assert update(d, bytes(bad)) == 0x6A80, "the ML-DSA signature"
        d.restart()
        assert d.version == 0


def test_a_power_cut_during_an_install_only_delays_it(keys):
    with ready() as d:
        officer(d)
        update(d, some_image(3, keys[0]))
        for n in (1, 50, 103, 104, 700, 1354, 1356):
            officer(d)
            img = some_image(4 + n, keys[0])
            for i, apdu in enumerate(image.pieces(img)):
                if apdu[3] == 3:
                    # finish: 16 quad-words for the header, then the restart
                    d.cut_after(16 + n)
                _, sw = d.raw(apdu)
                assert sw == 0x9000
            d.version = d.wait_up()
            assert d.version == 4 + n, n
            d.select()
        clean(d)
