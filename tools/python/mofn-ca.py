#!/usr/bin/env python3
"""M-of-N keys: several HSM boxes hold one ML-DSA-87 key, and some of them sign.

  mofn-ca.py make  --need 3 --name "Lab root" --out root.mofn       (all boxes plugged in)
  mofn-ca.py show  root.mofn
  mofn-ca.py root  root.mofn --cn "Lab Root" --out root.pem         (3 of the boxes plugged in)
  mofn-ca.py csr   root.mofn --cn "Lab Issuing CA" --out issuing.csr
  mofn-ca.py intermediate root.mofn --ca root.pem --csr issuing.csr --out issuing.pem
  mofn-ca.py issue root.mofn --ca root.pem --csr leaf.csr --days 90 --out leaf.pem
  mofn-ca.py crl   root.mofn --ca root.pem --revoke leaf.pem --out root.crl
  mofn-ca.py replace root.mofn                                      (the new box and 3 of the old ones plugged in)
  mofn-ca.py forget root.mofn --serial E66141040396962A

No box and no computer ever holds the key.  The certificates are ordinary
ones: nobody can tell that several boxes signed.

**Throwaway keys only.**  The method (Rime, threshold/README.md) is new, has
not been reviewed by others, and pending patents may cover it.

Making a key: every box shows a code, and so does this tool.  Compare all of
them, and press APPROVE on each box only if they are the same.  A computer
that cheats can't make them so.  About one try in a hundred ends with "once
more", and needs the presses again.

Signing: every box that signs shows a code of what it signs, and so does this
tool.  A computer that cheats shows you whatever you expect, so for keys that
matter work out the code on a second one: `mofn-ca.py code FILE` takes the
part of a certificate that is signed, which --save-signed writes to a file.
About one try in forty at 3 of 5 needs the presses again.

The .mofn file holds no secret, but without it the boxes can't sign: keep
copies.  If fewer boxes are left than a signature takes, the key is gone.

Replacing a lost box: as many of the others as a signature takes give a new
box its part, and the key and its certificates stay.  The new box and those
that help show a code.  Read it on the new box itself, and press APPROVE on
the others only if they show the same: who tricks them gets a part of the key.
**The lost box still works.**  If somebody may have it, make a new key instead.
A key that takes all its boxes can't replace one.

--serial NUMBER (again for each box) chooses boxes; without it, all that are
plugged in take part, or the first that are enough.  Needs what mldsa-ca.py
needs, and the program `mofn`: cargo build --release in threshold/pc.
"""
import argparse
import base64
import concurrent.futures
import hashlib
import importlib.util
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import threading

HERE = pathlib.Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("mldsa_ca", HERE / "mldsa-ca.py")
ca = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca)

MAKE, SIGN, EXCHANGE, LIST, DELETE, HELP, RESTORE = range(0x70, 0x77)
SLOTS = 8
ONCE_MORE = 3
ENDED = {0x66F1: "another box or this computer sent something wrong, or chance was against it",
         0x66F2: "this computer sent something wrong", 0x66F3: "one box sent something wrong",
         0x66F4: "the session was over", 0x66F5: "this computer sent something unreadable",
         0x66F6: "KeyCheck", 0x6600: "nobody pressed APPROVE in time", 0x6982: "the PIN is needed again"}


def program():
    """The Rust part, which does the arithmetic."""
    if os.environ.get("MOFN"):
        return os.environ["MOFN"]
    found = sorted((HERE / "../../threshold/pc/target").glob("*/release/mofn*"))
    found = [f for f in found if f.suffix in ("", ".exe")]
    if not found:
        raise SystemExit("the program `mofn` is missing: run `cargo build --release` in threshold/pc")
    return str(found[0])


def code_of(message):
    """What the boxes show for this message (with no context)."""
    text = base64.b32encode(hashlib.shake_256(b"\0" + message).digest(15)).decode()
    return " ".join(text[i : i + 4] for i in range(0, 24, 4))


def exchange(hsm, piece):
    """One piece for a box: the status (255: an error) and the bytes."""
    data = len(piece).to_bytes(2, "big") + piece if piece else b""
    out, sw = hsm._transmit(bytes([0x80, 0x54, EXCHANGE, 0, 0]) + data + b"\0\0")
    if sw == 0x9000 and out:
        return out[0], out[1:]
    return 255, ENDED.get(sw, f"the box refused: {sw:04X}").encode()


def run(args, boxes, say):
    """Carry messages between the boxes and the program.  True if it worked,
    False if it needs another try."""
    p = subprocess.Popen([program(), *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    lock = threading.Lock()

    def carry(number, piece):
        try:
            status, data = exchange(boxes[number], piece)
        except Exception as e:      # a box that was unplugged
            status, data = 255, f"the box went away: {e}".encode()
        with lock:
            try:
                p.stdin.write(struct.pack("<BBI", number, status, len(data)) + data)
                p.stdin.flush()
            except OSError:
                pass      # it has ended, and says why
    # A box works on one piece at a time, and the boxes side by side.
    with concurrent.futures.ThreadPoolExecutor(max(1, len(boxes))) as pool:
        while len(head := p.stdout.read(5)) == 5:
            number, n = struct.unpack("<BI", head)
            data = p.stdout.read(n)
            if number == 255:
                say(data.decode())
            else:
                pool.submit(carry, number, data)
        p.stdin.close()
    why = p.stderr.read().decode().strip()
    if p.wait() == ONCE_MORE:
        return False
    if p.returncode:
        raise SystemExit(why or "the program `mofn` failed")
    return True


def listed(hsm, slot):
    """A slot of a box: (t, n, its number, in use, name of the key), or None."""
    out, sw = hsm._transmit(bytes([0x80, 0x54, LIST, slot, 0, 0, 0]))
    if sw == 0x6A82:
        return None
    if sw in (0x6D00, 0x6A86, 0x6700):
        raise SystemExit("this box's firmware has no M-of-N keys")
    if sw != 0x9000:
        raise SystemExit(f"the box refused to list its M-of-N keys: {sw:04X}")
    return (*out[:4], out[4:])


def room(hsm, name):
    """An empty slot, or one with a key that was never finished."""
    for slot in range(SLOTS):
        if not (k := listed(hsm, slot)) or not k[3]:
            return slot
    raise SystemExit(f"{name} has no room for another M-of-N key")


def make(boxes, need, name, path, say=print, tries=5):
    """A key on all these boxes, which `need` of them can use."""
    if not 2 <= need <= len(boxes) <= 5:
        raise SystemExit("a key has 2 to 5 boxes, and 2 or more of them sign")
    if os.path.exists(path):
        raise SystemExit(f"{path} exists")
    slots = [room(hsm, f"box {number}") for number, hsm in enumerate(boxes, 1)]
    for _ in range(tries):
        for hsm, slot in zip(boxes, slots):
            hsm.command(0x80, 0x54, MAKE, slot)
        if run(["make", str(len(boxes)), str(need), name, path], boxes,
               lambda code: say(f"code: {code}\nIf every box shows this code, press APPROVE on each")):
            return Key(path)
        say("chance was against this key: once more")
    raise SystemExit(f"no key after {tries} tries, which is as good as impossible by chance")


class Key:
    """A key file."""

    def __init__(self, path):
        r = subprocess.run([program(), "show", path], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if r.returncode:
            raise SystemExit(r.stderr.strip())
        t, n, gid, self.code, public, self.name = r.stdout.rstrip("\n").split("\n", 5)
        self.path, self.need, self.count = path, int(t), int(n)
        self.gid, self.public = bytes.fromhex(gid), bytes.fromhex(public)

    def find(self, hsm):
        """Where a box keeps its part: (its number, slot), or None."""
        for slot in range(SLOTS):
            if (k := listed(hsm, slot)) and k[4] == self.gid and k[3]:
                return k[2], slot
        return None


class Group:
    """Boxes that sign together, in the place of one `Hsm` of mldsa-ca.py."""

    def __init__(self, key, boxes, say=print, tries=5, save=None):
        self.key, self.say, self.tries, self.save = key, say, tries, save
        found = {at[0]: (hsm, at[1]) for hsm in boxes if (at := key.find(hsm))}
        if len(found) < key.need:
            raise SystemExit(f"this key needs {key.need} of its {key.count} boxes, and {len(found)} of these "
                             f"have a part of it")
        self.numbers = sorted(found)[: key.need]
        self.boxes = [found[i] for i in self.numbers]

    def public_key(self, _):
        return self.key.public

    def sign(self, _, public, message):
        assert public == self.key.public
        if self.save:
            ca.write(self.save, message)
        who = ",".join(map(str, self.numbers))
        with tempfile.TemporaryDirectory() as t:
            paths = t + "/message", t + "/signature"
            pathlib.Path(paths[0]).write_bytes(message)
            self.say(f"code: {code_of(message)}\nIf boxes {who} show this code, press APPROVE on each")
            for _ in range(self.tries):
                for hsm, slot in self.boxes:
                    hsm.command(0x80, 0x54, SIGN, slot)
                if run(["sign", self.key.path, who, *paths], [hsm for hsm, _ in self.boxes], self.say):
                    return pathlib.Path(paths[1]).read_bytes()
                self.say("chance was against this signature: press once more on each")
        raise SystemExit(f"no signature after {self.tries} tries, which is as good as impossible by chance")


def replace(key, boxes, lost=None, say=print):
    """Give the one box without a part of the key the part of the lost box.
    Returns its number."""
    if key.need == key.count:
        raise SystemExit("this key takes all its boxes, so nothing is left to replace one from: make a new key")
    found, new = {}, []
    for hsm in boxes:
        if at := key.find(hsm):
            found[at[0]] = (hsm, at[1])
        else:
            new.append(hsm)
    if len(new) != 1:
        raise SystemExit(f"plug in one box that has no part of this key yet: {len(new)} of these have none")
    if len(found) < key.need:
        raise SystemExit(f"{key.need} of the key's other boxes have to help, and {len(found)} of them are here")
    missing = [i for i in range(1, key.count + 1) if i not in found]
    if lost is None and len(missing) == 1:
        lost = missing[0]
    if lost not in missing:
        raise SystemExit(f"name the lost box with --lost: one of {', '.join(map(str, missing)) or 'none, all are here'}")
    helpers = sorted(found)[: key.need]
    slot = room(new[0], "the new box")
    new[0].command(0x80, 0x54, RESTORE, slot)
    for i in helpers:
        found[i][0].command(0x80, 0x54, HELP, found[i][1])
    who = ",".join(map(str, helpers))
    if not run(["repair", key.path, str(lost), str(len(helpers))], new + [found[i][0] for i in helpers],
               lambda code: say(f"code: {code}\nIf the new box and boxes {who} show this code, press APPROVE on each")):
        raise SystemExit("the program `mofn` failed")
    if key.find(new[0]) != (lost, slot):
        raise SystemExit("the new box doesn't show its part of the key")
    return lost


def connect(serials):
    """Logged in to these boxes, or to all that are plugged in."""
    names = [None] * len(serials) if serials else ca.readers()
    if not names:
        raise SystemExit("no HSM found: is it plugged in, and is the smart-card service running?")
    boxes = [ca.connect(serial=s) for s in serials] if serials else [ca.connect(reader=n) for n in names]
    for number, hsm in enumerate(boxes, 1):
        print(f"box {number} of {len(boxes)}: {(serials or names)[number - 1]}", file=sys.stderr)
        hsm.login()
    return boxes


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def cmd(name, *args, key=True, boxes=True):
        p = sub.add_parser(name)
        if key:
            p.add_argument("key", help="the .mofn file")
        if boxes:
            p.add_argument("--serial", action="append", default=[], metavar="NUMBER", help="a box; again for each")
        for flag, kw in args:
            p.add_argument(flag, **kw)
    must, many = {"required": True}, {"action": "append", "default": [], "metavar": "URL"}
    out, cn = ("--out", must), ("--cn", must)
    signed = ("--save-signed", {"metavar": "FILE", "help": "write what the boxes sign to this file too"})
    days = lambda n: ("--days", {"type": int, "default": n})
    where = ("--crl-url", many), ("--issuer-url", many), ("--purpose", {
        "action": "append", "default": [], "choices": ca.PURPOSES})
    cmd("make", ("--need", {"required": True, "type": int, "help": "how many boxes a signature takes"}),
        ("--name", must), out, key=False)
    cmd("show", boxes=False)
    cmd("code", ("file", {}), key=False, boxes=False)
    cmd("root", cn, days(3650), ("--path-len", {"type": int}), out, signed)
    cmd("csr", cn, out, signed)
    cmd("intermediate", ("--ca", must), ("--csr", must), days(1825), ("--path-len", {"type": int, "default": 0}),
        *where, out, signed)
    cmd("issue", ("--ca", must), ("--csr", must), days(90), *where, out, signed)
    cmd("crl", ("--ca", must), ("--revoke", {"action": "append", "default": [], "metavar": "CERT"}),
        ("--previous", {}), days(30), out, signed)
    cmd("replace", ("--lost", {"type": int, "metavar": "NUMBER", "help": "the number of the lost box in this key, "
                               "if more than one is missing"}))
    cmd("forget")
    a = ap.parse_args()
    read = lambda path: pathlib.Path(path).read_bytes()
    if a.cmd == "code":
        print(code_of(read(a.file)))
        return
    if a.cmd == "make":
        key = make(connect(a.serial), a.need, a.name, a.out)
        print(f"wrote {a.out}: any {key.need} of these {key.count} boxes sign")
        return
    key = Key(a.key)
    if a.cmd == "show":
        print(f"{key.name}: {key.need} of {key.count} boxes\nmade with code: {key.code}\n"
              f"public key SHA-256: {hashlib.sha256(key.public).hexdigest()}")
        return
    if os.path.exists(getattr(a, "out", "")):
        raise SystemExit(f"{a.out} exists")
    if a.cmd in ("intermediate", "issue"):
        more = ca.extras(a.crl_url, a.issuer_url, a.purpose, a.cmd == "intermediate")
    boxes = connect(a.serial)
    if a.cmd == "replace":
        number = replace(key, boxes, a.lost)
        print(f"The new box is box {number} of {key.name}.  The lost one still works: if somebody may have it, "
              "make a new key")
        return
    if a.cmd == "forget":
        if len(boxes) != 1 or not (at := key.find(boxes[0])):
            raise SystemExit("name one box that has a part of this key")
        print(f"Box {at[0]}'s part of {key.name} will be gone for good.  Press APPROVE on it")
        boxes[0].command(0x80, 0x54, DELETE, at[1])
        return
    group, x509 = Group(key, boxes, save=a.save_signed), ca.x509
    if a.cmd == "root":
        made = ca.root(group, 0, a.cn, a.days, a.path_len)
    elif a.cmd == "csr":
        made = ca.request(group, 0, a.cn)
    else:
        issuer = x509.load_pem_x509_certificate(read(a.ca))
        if a.cmd == "crl":
            certs = [x509.load_pem_x509_certificate(read(f)) for f in a.revoke]
            previous = x509.load_pem_x509_crl(read(a.previous)) if a.previous else None
            made = ca.revocation_list(group, 0, issuer, certs, a.days, previous)
        else:
            as_ca = a.cmd == "intermediate"
            made = ca.issue(group, 0, issuer, x509.load_pem_x509_csr(read(a.csr)), a.days, as_ca,
                            a.path_len if as_ca else None, more)
    ca.write(a.out, made.public_bytes(ca.serialization.Encoding.PEM))


if __name__ == "__main__":
    main()
