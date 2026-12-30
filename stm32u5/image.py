#!/usr/bin/env python3
"""Make and check images for the STM32U5A5's first-stage loader.

    image.py make ELF OUT.bin --key KEY.pem --security N --release 2.3.0
                              [--self-check-seed FILE]
    image.py check IMAGE.bin [--public HEX]
    image.py public KEY.pem            (what HSM_BOOT_KEYS wants)
    image.py bench LOADER_ELF IMAGE.bin OUT.bin
    image.py split IMAGE.bin           (the APDUs that send it, in hex)

`make` first signs the firmware's own ML-DSA self-check (as
tools/sign-firmware.py does for the RP2350), then the image with ECDSA P-256.
Raise --security only for a release that must never be undone: a device that
has started it refuses every image with a lower number from then on.

`bench` puts the loader and an image into one file for a new, open chip:
write it to 0x08000000.  The image format is in u5boot/src/image.rs.
Needs `cryptography` 46+ with ML-DSA.
"""
import argparse
import hashlib
import importlib.util
import os
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
HEADER, VECTORS, PAGE = 256, 1024, 8192
SLOT, FIRST_PAGE, LOADER = 103 * PAGE, 10, 8 * PAGE
MAGIC, FORMAT, CHIP = b"HSMU5IMG", 1, 0x481
PIECE = 1024


def sign_firmware():
    spec = importlib.util.spec_from_file_location("sign_firmware", os.path.join(HERE, "../tools/sign-firmware.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def header(content, security, release):
    """The signed part, bytes 0..128; `content` is everything from 256 on."""
    h = struct.pack("<8s6I", MAGIC, FORMAT, HEADER + len(content), security, release, VECTORS, CHIP)
    return (h + hashlib.sha256(content).digest()).ljust(128, b"\0")


def load_key(path):
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.serialization import load_pem_private_key

    key = load_pem_private_key(open(path, "rb").read(), None)
    if not isinstance(key, ec.EllipticCurvePrivateKey) or key.curve.name != "secp256r1":
        sys.exit("not a P-256 key")
    return key


def public(key):
    n = key.public_key().public_numbers()
    return n.x.to_bytes(32, "big") + n.y.to_bytes(32, "big")


def seal(flat, key, security, release):
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature

    content = bytes(flat[HEADER:])
    content += b"\xff" * (-len(content) % 16)
    if HEADER + len(content) > SLOT:
        sys.exit(f"{HEADER + len(content)} bytes don't fit the slot of {SLOT}")
    signed = header(content, security, release)
    r, s = decode_dss_signature(key.sign(signed, ec.ECDSA(hashes.SHA256())))
    return signed + r.to_bytes(32, "big") + s.to_bytes(32, "big") + bytes(64) + content


def check(image, keys):
    """Everything the loader checks except the version log."""
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.asymmetric.utils import encode_dss_signature

    if len(image) < VECTORS or len(image) > SLOT or len(image) % 16:
        sys.exit("wrong length")
    security, release = struct.unpack_from("<2I", image, 16)
    if image[:128] != header(image[HEADER:], security, release) or any(image[192:HEADER]):
        sys.exit("the header does not fit the image")
    num = lambda b: int.from_bytes(b, "big")
    sig = encode_dss_signature(num(image[128:160]), num(image[160:192]))
    for k in keys:
        pub = ec.EllipticCurvePublicNumbers(num(k[:32]), num(k[32:]), ec.SECP256R1()).public_key()
        try:
            pub.verify(sig, image[:128], ec.ECDSA(hashes.SHA256()))
            return security, release
        except InvalidSignature:
            pass
    sys.exit("not signed with this key")


def pieces(image):
    """The update commands, for a device with the SO-PIN verified."""

    def apdu(p2, data=b""):
        lc = b"\0" + struct.pack(">H", len(data)) if data else b""
        return bytes([0x80, 0x54, 0x6E, p2]) + lc + data

    yield apdu(1, image[:HEADER])
    for at in range(HEADER, len(image), PIECE):
        yield apdu(2, struct.pack(">I", at) + image[at : at + PIECE])
    yield apdu(3)


def make(a):
    major, minor, patch = (int(x) for x in a.release.split("."))
    with tempfile.TemporaryDirectory() as t:
        elf = os.path.join(t, "elf")
        shutil.copy(a.elf, elf)
        cmd = [sys.executable, os.path.join(HERE, "../tools/sign-firmware.py"), elf, "--board", "stm32u5"]
        subprocess.run(cmd + (["--key", a.self_check_seed] if a.self_check_seed else []), check=True)
        tool = sign_firmware()
        tool.FLASH, tool.FIRST = tool.FLASH_U5, tool.FIRST_U5
        flat = tool.flatten(open(elf, "rb").read())
    key = load_key(a.key)
    image = seal(flat, key, a.security, major << 16 | minor << 8 | patch)
    check(image, [public(key)])
    open(a.out, "wb").write(image)
    print(f"{a.out}: {len(image)} of {SLOT} bytes, security version {a.security}, release {a.release}")


def bench(a):
    tool = sign_firmware()
    tool.FLASH = 0x0C000000
    loader = tool.flatten(open(a.loader, "rb").read())
    if len(loader) > LOADER:
        sys.exit("the loader is too large")
    image = open(a.image, "rb").read()
    open(a.out, "wb").write(bytes(loader).ljust(FIRST_PAGE * PAGE, b"\xff") + image)
    if b"HSM-U5-TEST-KEY!" in loader:
        print("This loader accepts the shared TEST key: never lock a chip with it.")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("make")
    m.add_argument("elf")
    m.add_argument("out")
    m.add_argument("--key", required=True)
    m.add_argument("--security", type=int, required=True)
    m.add_argument("--release", required=True)
    m.add_argument("--self-check-seed")
    c = sub.add_parser("check")
    c.add_argument("image")
    c.add_argument("--public", default=open(os.path.join(HERE, "test-boot-key.hex")).read().strip())
    u = sub.add_parser("public")
    u.add_argument("key")
    b = sub.add_parser("bench")
    b.add_argument("loader")
    b.add_argument("image")
    b.add_argument("out")
    s = sub.add_parser("split")
    s.add_argument("image")
    a = p.parse_args()
    if a.cmd == "make":
        make(a)
    elif a.cmd == "check":
        security, r = check(open(a.image, "rb").read(), [bytes.fromhex(k) for k in a.public.split(",")])
        print(f"good: security version {security}, release {r >> 16}.{r >> 8 & 255}.{r & 255}")
    elif a.cmd == "public":
        print(public(load_key(a.key)).hex())
    elif a.cmd == "bench":
        bench(a)
    else:
        for x in pieces(open(a.image, "rb").read()):
            print(x.hex())


if __name__ == "__main__":
    main()
