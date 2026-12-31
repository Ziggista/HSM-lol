#!/usr/bin/env python3
"""Make and check images for the STM32U5A5's first-stage loader.

    image.py new-key NAME              (writes NAME.pem and NAME.seed)
    image.py public NAME               (what HSM_BOOT_KEYS wants)
    image.py make ELF OUT.bin --key NAME --security N --release 2.3.0
                              [--self-check-seed FILE]
    image.py check IMAGE.bin [--public HEX]
    image.py bench LOADER_ELF IMAGE.bin OUT.bin
    image.py split IMAGE.bin           (the APDUs that send it, in hex)

`make` first signs the firmware's own ML-DSA self-check (as
tools/sign-firmware.py does for the RP2350), then the image with ECDSA P-256
and with ML-DSA-87.  The loader wants both, so an owner's key is two files:
NAME.pem, and NAME.seed with the 32 bytes of the ML-DSA key in hex.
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
MAGIC, FORMAT, CHIP = b"HSMU5IMG", 2, 0x481
CONTEXT, PK, SIG = b"pico2hsm STM32U5 image", 2592, 4627
END_PART = (PK + SIG + 15) // 16 * 16
PIECE = 1024


def sign_firmware():
    spec = importlib.util.spec_from_file_location("sign_firmware", os.path.join(HERE, "../tools/sign-firmware.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def header(code, security, release):
    """The signed part, bytes 0..128."""
    h = struct.pack("<8s6I", MAGIC, FORMAT, HEADER + len(code) + END_PART, security, release, VECTORS, CHIP)
    return (h + hashlib.sha384(code).digest()).ljust(128, b"\0")


def load_key(name):
    """(P-256 key, ML-DSA-87 key) from NAME.pem and NAME.seed."""
    from cryptography.hazmat.primitives.asymmetric import ec, mldsa
    from cryptography.hazmat.primitives.serialization import load_pem_private_key

    name = name.removesuffix(".pem").removesuffix(".seed")
    with open(name + ".pem", "rb") as f:
        key = load_pem_private_key(f.read(), None)
    if not isinstance(key, ec.EllipticCurvePrivateKey) or key.curve.name != "secp256r1":
        sys.exit("not a P-256 key")
    with open(name + ".seed") as f:
        return key, mldsa.MLDSA87PrivateKey.from_seed_bytes(bytes.fromhex(f.read()))


def new_key(name):
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat

    pem = ec.generate_private_key(ec.SECP256R1()).private_bytes(Encoding.PEM, PrivateFormat.PKCS8, NoEncryption())
    for path, data in ((name + ".pem", pem), (name + ".seed", os.urandom(32).hex().encode() + b"\n")):
        # Never overwrite: a lost key means no more updates.
        with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as f:
            f.write(data)
        print(f"wrote {path}")


def public(key):
    n = key[0].public_key().public_numbers()
    pq = hashlib.sha384(key[1].public_key().public_bytes_raw()).digest()
    return n.x.to_bytes(32, "big") + n.y.to_bytes(32, "big") + pq


def seal(flat, key, security, release):
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature

    code = bytes(flat[HEADER:])
    code += b"\xff" * (-len(code) % 16)
    if HEADER + len(code) + END_PART > SLOT:
        sys.exit(f"{HEADER + len(code) + END_PART} bytes don't fit the slot of {SLOT}")
    signed = header(code, security, release)
    r, s = decode_dss_signature(key[0].sign(signed, ec.ECDSA(hashes.SHA256())))
    end = key[1].public_key().public_bytes_raw() + key[1].sign(signed, CONTEXT)
    return (signed + r.to_bytes(32, "big") + s.to_bytes(32, "big") + bytes(64)
            + code + end.ljust(END_PART, b"\0"))


def check(image, keys):
    """Everything the loader checks except the version log."""
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec, mldsa
    from cryptography.hazmat.primitives.asymmetric.utils import encode_dss_signature

    if len(image) <= VECTORS + END_PART or len(image) > SLOT or len(image) % 16:
        sys.exit("wrong length")
    security, release = struct.unpack_from("<2I", image, 16)
    code, end = image[HEADER:-END_PART], image[-END_PART:]
    if image[:128] != header(code, security, release) or any(image[192:HEADER]) or any(end[PK + SIG:]):
        sys.exit("the header does not fit the image")
    num = lambda b: int.from_bytes(b, "big")
    sig = encode_dss_signature(num(image[128:160]), num(image[160:192]))
    for k in keys:
        if hashlib.sha384(end[:PK]).digest() != k[64:]:
            continue
        pub = ec.EllipticCurvePublicNumbers(num(k[:32]), num(k[32:64]), ec.SECP256R1()).public_key()
        try:
            pub.verify(sig, image[:128], ec.ECDSA(hashes.SHA256()))
            mldsa.MLDSA87PublicKey.from_public_bytes(end[:PK]).verify(end[PK:PK + SIG], image[:128], CONTEXT)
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
    n = sub.add_parser("new-key")
    n.add_argument("name")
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
    elif a.cmd == "new-key":
        new_key(a.name)
    elif a.cmd == "public":
        print(public(load_key(a.key)).hex())
    elif a.cmd == "bench":
        bench(a)
    else:
        for x in pieces(open(a.image, "rb").read()):
            print(x.hex())


if __name__ == "__main__":
    main()
