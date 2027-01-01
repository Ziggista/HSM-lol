#!/usr/bin/env python3
"""Sign the firmware's own integrity check (ML-DSA-87) into a built ELF.

    sign-firmware.py ELF [--key SEED_FILE | --signature-from RELEASE_ELF]
    sign-firmware.py ELF --check
    sign-firmware.py ELF --flat OUT.bin      (only write the flash image)

Add --board stm32u5 or stm32h7 for those boards; image.py does it for you.

Run it after `cargo build` and before `picotool seal`, which signs the whole
image for secure boot.  At every start the firmware checks this signature
(crypto/selftest.rs) and refuses all commands if its flash is damaged.

Without --key a new key signs this one build and is then thrown away.  That
is enough: the public key is inside the image, so this check finds damage.
Keeping out other people's firmware is the job of secure boot.

--signature-from copies the signature of a published release into your own
build of the same source.  It fits only if the two are the same, so that is
how to check a release: see tools/release.sh.

SEED_FILE is 32 random bytes, or 64 hex digits.  Needs `cryptography` 46+
with ML-DSA (OpenSSL 3.5+).
"""
import argparse
import hashlib
import os
import struct
import sys

FLASH, BOOT_BLOCK = 0x10000000, 256
# STM32U5A5: where the installed image starts, and its header's size (u5boot).
FLASH_U5, FIRST_U5 = 0x0C014000, 1024
# STM32H7S3: where the loader copies the image to; and on the emulated board.
FLASH_H7, FLASH_EMU_H7 = 0x90000000, 0x60000000
FIRST = 0
MAGIC, CONTEXT = b"pico2hsm-imgsig2", b"pico2hsm firmware"
PK, SIG = 2592, 4627


def segments(elf):
    """(file offset, flash offset, size) of everything loaded into flash."""
    if elf[:6] != b"\x7fELF\x01\x01":
        sys.exit("not a 32-bit little-endian ELF file")
    table, count = struct.unpack_from("<I", elf, 28)[0], struct.unpack_from("<H", elf, 44)[0]
    out = []
    for i in range(count):
        kind, off, _, paddr, size = struct.unpack_from("<5I", elf, table + 32 * i)
        if kind == 1 and size:
            out.append((off, paddr - FLASH, size))
    if not out or min(s[1] for s in out) != FIRST:
        sys.exit("the image does not start at the start of flash (--board?)")
    return out


def close_gaps(elf):
    """Put the alignment bytes between two segments into the first one.

    What a loader writes there is up to it (picotool's UF2 has 00, erased
    flash has FF), and the firmware hashes them."""
    table, count = struct.unpack_from("<I", elf, 28)[0], struct.unpack_from("<H", elf, 44)[0]
    segs = sorted(segments(elf), key=lambda s: s[1])
    for (off, at, n), (next_off, next_at, _) in zip(segs, segs[1:]):
        gap = next_at - at - n
        if gap == 0 or next_at <= BOOT_BLOCK:  # the firmware's hash starts there
            continue
        if not 0 < gap < 256:
            sys.exit(f"can't close the gap of {gap} bytes at {at + n:#x} in the image")
        if next_off - off - n != gap or any(elf[off + n : next_off]):
            # No room for them in the file (a matter of the sizes before it):
            # move the segment to the end, where there is.
            off = move_to_end(elf, off, n, gap)
        for i in range(count):
            head = table + 32 * i
            if struct.unpack_from("<2I", elf, head) == (1, off):
                struct.pack_into("<2I", elf, head + 16, n + gap, n + gap)


def move_to_end(elf, off, n, extra):
    """Move n bytes of the file, followed by `extra` zeros, with the program
    and section headers that point at them.  Returns the new offset."""
    new = (len(elf) + 15) // 16 * 16
    elf += bytes(new - len(elf)) + elf[off : off + n] + bytes(extra)
    elf[off : off + n] = bytes(n)
    phoff, shoff = struct.unpack_from("<2I", elf, 28)
    phnum, _, shnum = struct.unpack_from("<3H", elf, 44)
    for table, size, count, field in ((phoff, 32, phnum, 4), (shoff, 40, shnum, 16)):
        for at in range(table, table + size * count, size):
            old = struct.unpack_from("<I", elf, at + field)[0]
            if off <= old < off + n:
                struct.pack_into("<I", elf, at + field, old - off + new)
    return new


def flatten(elf):
    segs = segments(elf)
    flat = bytearray(b"\xff" * max(at + n for _, at, n in segs))
    for off, at, n in segs:
        flat[at : at + n] = elf[off : off + n]
    return flat


def main():
    global FLASH, FIRST
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("elf")
    p.add_argument("--key", help="file with the 32-byte ML-DSA seed to sign with")
    p.add_argument("--signature-from", metavar="ELF", help="use the signature of this release")
    p.add_argument("--check", action="store_true", help="only check the signature that is there")
    p.add_argument("--flat", metavar="OUT", help="only write the flash image as a flat file")
    p.add_argument("--board", choices=["rp2350", "stm32u5", "stm32h7", "emu-h7"], default="rp2350")
    a = p.parse_args()
    if a.board == "stm32u5":
        FLASH, FIRST = FLASH_U5, FIRST_U5
    elif a.board != "rp2350":
        FLASH, FIRST = {"stm32h7": FLASH_H7, "emu-h7": FLASH_EMU_H7}[a.board], FIRST_U5
    elf = bytearray(open(a.elf, "rb").read())
    if a.flat:
        open(a.flat, "wb").write(flatten(elf))
        return
    if elf.count(MAGIC) != 1:
        sys.exit("no signature block in this image (built without the mldsa feature?)")
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives.asymmetric import mldsa

    if not a.check:
        close_gaps(elf)
    at = elf.index(MAGIC)
    flash_at = next(f + at - o for o, f, n in segments(elf) if o <= at < o + n)
    sig_at = 16 + 4 + PK

    def digest():
        flat = flatten(elf)
        size = struct.unpack_from("<I", elf, at + 16)[0]
        h = hashlib.sha384(flat[BOOT_BLOCK : flash_at + sig_at])
        h.update(flat[flash_at + sig_at + SIG : size])
        return h.digest()

    def check(problem):
        pk = bytes(elf[at + 20 : at + sig_at])
        try:
            if not any(pk):
                sys.exit("not signed")
            mldsa.MLDSA87PublicKey.from_public_bytes(pk).verify(
                bytes(elf[at + sig_at : at + sig_at + SIG]), digest(), CONTEXT
            )
        except InvalidSignature:
            sys.exit(problem)
        print("signature good, public key SHA-256", hashlib.sha256(pk).hexdigest())

    if a.check:
        check("the signature does NOT match the image")
        return
    if a.signature_from:
        release = open(a.signature_from, "rb").read()
        if release.count(MAGIC) != 1:
            sys.exit("no signature block in the release")
        r = release.index(MAGIC)
        elf[at : at + sig_at + SIG] = release[r : r + sig_at + SIG]
        check("this build is NOT the same as the release")
        with open(a.elf, "wb") as f:
            f.write(elf)
        return

    seed = open(a.key, "rb").read() if a.key else os.urandom(32)
    if len(seed) != 32:
        seed = bytes.fromhex(seed.decode())
    key = mldsa.MLDSA87PrivateKey.from_seed_bytes(seed)
    pk = key.public_key().public_bytes_raw()
    elf[at + 16 : at + 20] = struct.pack("<I", len(flatten(elf)))
    elf[at + 20 : at + sig_at] = pk
    elf[at + sig_at : at + sig_at + SIG] = key.sign(digest(), CONTEXT)
    with open(a.elf + ".tmp", "wb") as f:
        f.write(elf)
    os.replace(a.elf + ".tmp", a.elf)
    print("signed, public key SHA-256", hashlib.sha256(pk).hexdigest())


if __name__ == "__main__":
    main()
