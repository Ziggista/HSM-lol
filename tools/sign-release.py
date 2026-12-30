#!/usr/bin/env python3
"""Sign a release for one board, offline, with that board's own key.

  sign-release.py new-board NAME --out FOLDER           two keys and board.json
  sign-release.py new-board NAME --out FOLDER --test    one shared test key
  sign-release.py sign --release DIR --board board.json --key key0.pem --out DIR

A release is an unsigned image and flash layout (tools/release.sh).  A board
with secure boot on runs only what one of its own two keys has signed: key 0,
the working key, or key 1, the spare.  board.json holds their fingerprints
and no secret.  `sign` refuses a key that isn't the board's, because the
board would refuse the firmware too.

Install the signed firmware with the update command: `mldsa-ca.py
update-mode`, then `picotool load -x pico2hsm-....uf2`.  The flash layout is
installed once, at provisioning.

A test board uses the shared test key ("purpose": "test"), and everything
signed for it has TEST-ONLY in its name.  Never give a test board to anyone:
whoever has the test key can put any firmware on it.

THE KEYS CAN'T BE REPLACED.  An owner who loses both keeps a working board
that can never be updated again.

Needs `cryptography` and picotool 2.2.0 built with signing (--picotool, or
PICOTOOL, or on the PATH).
"""
import argparse
import getpass
import hashlib
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ec

HERE = pathlib.Path(__file__).parent
# The project's shared test key.  Its private half is kept out of git.
TEST_KEY = (HERE / "test-boot-key.sha256").read_text().split()[0]


def fingerprint(public):
    """SHA-256 of X || Y: what the board's fuses hold."""
    raw = public.public_bytes(serialization.Encoding.X962,
                              serialization.PublicFormat.UncompressedPoint)
    return hashlib.sha256(raw[1:]).hexdigest()


def load_key(path):
    data = pathlib.Path(path).read_bytes()
    try:
        key = serialization.load_pem_private_key(data, None)
    except TypeError:
        key = serialization.load_pem_private_key(data, getpass.getpass(f"password of {path}: ").encode())
    if not isinstance(key, ec.EllipticCurvePrivateKey) or not isinstance(key.curve, ec.SECP256K1):
        sys.exit(f"{path} is not a secp256k1 key, the only kind the RP2350 accepts")
    return key


def pem(key):
    return key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.TraditionalOpenSSL,
                             serialization.NoEncryption())


def write_secret(path, data):
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as f:
        f.write(data)


def read_board(path):
    """(name, is a test board, fingerprints by slot) of a board.json."""
    b = json.loads(pathlib.Path(path).read_text())
    keys, test = [k.lower() for k in b["bootkeys"]], b["purpose"] == "test"
    if b["purpose"] not in ("test", "owner") or not all(len(bytes.fromhex(k)) == 32 for k in keys):
        sys.exit(f"{path} is not a board file")
    if not test and (len(keys) != 2 or keys[0] == keys[1]):
        sys.exit("an owner's board needs two different keys: a working key and a spare")
    if not test and TEST_KEY in keys:
        sys.exit("this board lists the shared TEST key, so it can't be an owner's board")
    if not b["board"].replace("-", "").replace("_", "").isalnum():
        sys.exit("a board's name is letters, digits, - and _")
    return b["board"], test, keys


def signer(flat):
    """Fingerprint of the key in an image's or layout's block loop."""
    found, at = None, 0
    for _ in range(4):
        if flat[at : at + 4] != b"\xd3\xde\xff\xff":
            sys.exit("no RP2350 block where one should be")
        item = at + 4
        while flat[item] != 0xFF:
            size = struct.unpack_from("<H", flat, item + 1)[0] if flat[item] & 0x80 else flat[item + 1]
            if flat[item] == 0x09:
                found = hashlib.sha256(flat[item + 4 : item + 68]).hexdigest()
            item += 4 * size
        at += struct.unpack_from("<i", flat, item + 4)[0]
        if at == 0:
            return found
    sys.exit("damaged block loop")


def uf2_flat(data):
    """The flash contents a UF2 file writes, from the start of flash."""
    out = bytearray()
    for i in range(0, len(data), 512):
        addr, size = struct.unpack_from("<II", data, i + 12)
        at = addr - 0x10000000
        if 0 <= at < 1 << 21:  # picotool may add a block at the end of a 16 MB flash (E10)
            out.extend(b"\xff" * (at + size - len(out)))
            out[at : at + size] = data[i + 32 : i + 32 + size]
    return bytes(out)


def new_board(a):
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, mode=0o700)
    keys = [ec.generate_private_key(ec.SECP256K1()) for _ in range(1 if a.test else 2)]
    for i, k in enumerate(keys):
        write_secret(out / f"key{i}.pem", pem(k))
    board = {"board": a.name, "purpose": "test" if a.test else "owner",
             "bootkeys": [fingerprint(k.public_key()) for k in keys]}
    (out / "board.json").write_text(json.dumps(board, indent=2) + "\n")
    print(json.dumps(board, indent=2))
    if not a.test:
        print("key0.pem is the working key and key1.pem the spare.  Give both to the owner on two\n"
              "media, kept apart from the board, and delete your copy.  They can't be replaced.")


def sign(a):
    name, test, keys = read_board(a.board)
    release, out = pathlib.Path(a.release), pathlib.Path(a.out)
    for line in (release / "SHA256SUMS").read_text().splitlines():
        want, file = line.split()
        if hashlib.sha256((release / file).read_bytes()).hexdigest() != want:
            sys.exit(f"{file} does not match the release's SHA256SUMS")
    (elf,), (table,) = release.glob("*-unsigned.elf"), release.glob("pt_*.json")
    r = subprocess.run([sys.executable, HERE / "sign-firmware.py", elf, "--check"],
                       capture_output=True, text=True)
    if r.returncode:
        sys.exit("release self-check: " + r.stderr)
    release_key = r.stdout.split()[-1]
    if a.release_key and a.release_key.lower() != release_key:
        sys.exit(f"this release is from another key: {release_key}")

    key = load_key(a.key)
    mine = fingerprint(key.public_key())
    if mine not in keys:
        sys.exit(f"REFUSED: {a.key} is not a key of board {name}, which would not run this firmware\n"
                 f"  this key: {mine}\n" + "".join(f"  key {i}:    {k}\n" for i, k in enumerate(keys)))
    slot = keys.index(mine)
    tag = f"{name}-key{slot}" + ("-TEST-ONLY" if test else "")
    out.mkdir(parents=True, exist_ok=True)
    image, layout = out / f"pico2hsm-{tag}.uf2", out / f"flash-layout-{tag}.uf2"

    def picotool(*args):
        r = subprocess.run([a.picotool, *map(str, args)], capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"picotool {args[0]} failed:\n{r.stdout}{r.stderr}")
        return r.stdout

    # The seal's OTP file turns secure boot on when loaded: it goes with the folder.
    with tempfile.TemporaryDirectory(dir="/dev/shm" if os.path.isdir("/dev/shm") else None) as d:
        d = pathlib.Path(d)
        write_secret(d / "k.pem", pem(key))
        picotool("seal", "--hash", "--sign", elf, "-t", "elf", d / "s.elf", "-t", "elf", d / "k.pem", d / "otp.json")
        picotool("uf2", "convert", d / "s.elf", "-t", "elf", image, "-t", "uf2", "--family", "rp2350-arm-s")
        picotool("partition", "create", table, layout, "-t", "uf2", "--sign", d / "k.pem", "-t", "pem")
        info = picotool("info", "-a", d / "s.elf", "-t", "elf")
    if "signature:          verified" not in " ".join(info.split("\n")) and "verified" not in info:
        sys.exit("picotool does not accept its own signature:\n" + info)

    # Check what will be loaded: our key, and nothing changed but the seal.
    plain, sealed = (release / elf.name.replace(".elf", ".bin")).read_bytes(), uf2_flat(image.read_bytes())
    if signer(sealed) != mine or signer(uf2_flat(layout.read_bytes())) != mine:
        sys.exit("the result is not signed with this key")
    if sealed[256 : len(plain)] != plain[256:]:
        sys.exit("signing changed the firmware")
    sums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in (image, layout))
    (out / f"SHA256SUMS-{tag}").write_text(sums)
    print(f"signed for board {name} with its {'working key' if slot == 0 else 'spare key'} ({mine[:16]}...)\n"
          f"release key {release_key}\n{sums}", end="")
    if test:
        print("TEST ONLY: signed with a shared test key.  Not for a board that holds real keys.")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(required=True)
    n = sub.add_parser("new-board")
    n.add_argument("name")
    n.add_argument("--out", required=True)
    n.add_argument("--test", action="store_true")
    n.set_defaults(run=new_board)
    s = sub.add_parser("sign")
    for o in ("--release", "--board", "--key", "--out"):
        s.add_argument(o, required=True)
    s.add_argument("--release-key", help="fingerprint of the project's release key, to insist on")
    s.add_argument("--picotool", default=os.environ.get("PICOTOOL", "picotool"))
    s.set_defaults(run=sign)
    a = p.parse_args()
    a.run(a)


if __name__ == "__main__":
    main()
