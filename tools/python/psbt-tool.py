#!/usr/bin/env python3
"""Bitcoin multisig (PSBT) with pico2hsm boards.  Test networks only.

Needs firmware with the `wallet` feature on a version 4 board with its screen.

Set up, once.  Each board makes its own key:
  psbt-tool.py key     --key 1 --name alice                  writes alice.signer
  psbt-tool.py wallet  --name lab --threshold 2 --network regtest \\
                       alice.signer bob.signer carol.signer  writes lab.wallet
  psbt-tool.py register --key 1 --wallet lab.wallet          on every board
`wallet` needs no board.  It prints the descriptor for Bitcoin Core or Sparrow.

`register` shows a check code on the board's screen.  Write it down from the
SCREEN of each board and compare: all must be the same.  Nothing this
computer prints can take the place of that.

Use:
  psbt-tool.py address --key 1 --wallet lab.wallet --index 0
  psbt-tool.py sign    --key 1 --wallet lab.wallet pay.psbt --out pay-alice.psbt
Give the result to the next signer, or let each sign the same file and
combine them in the wallet program.  The board needs every earlier
transaction in full.  If the PSBT lacks one, add `--earlier FILE` (raw or
hex) or ask your own node:
  --node "bitcoin-cli -regtest -rpcwallet=lab"

Keep a copy of lab.wallet with every board and every backup: a lost board
can't be replaced without it.  It can't spend, but it shows your balances.

Backup: `mldsa-ca.py split`, then `backup`, as for any other key.  If no
board is left, a backup and enough shares give the 24 words that other
wallets take.  Only on a computer that is offline and stays offline:
  psbt-tool.py words --backup key1.wrapped --share alice.key:share-alice.sealed ...

Needs `pyscard`; `words` also needs `cryptography`.
"""
import argparse
import base64
import getpass
import hashlib
import importlib.util
import json
import os
import pathlib
import shlex
import struct
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
PATH = "48h/1h/0h/2h"
NETWORKS = {"testnet": 0, "regtest": 1}
INS = 0x5A
MAX_PSBT = 32 * 1024

ERRORS = {
    0x6401: "the board has no working screen, so it signs nothing",
    0x6600: "not approved on the board",
    0x6982: "the board wants the PIN first",
    0x6985: "the board refused this step (is the key there, and was the wallet registered?)",
    0x6A82: "no such key",
    0x6D00: "this firmware has no wallet commands",
    0x6410: "the PSBT is damaged",
    0x6411: "the PSBT has the same record twice",
    0x6412: "too large: 32 inputs and 16 outputs at most",
    0x6413: "the PSBT has a version the board doesn't know",
    0x6414: "an unknown transaction version",
    0x6415: "it spends the same coin twice",
    0x6416: "an input is final already",
    0x6417: "an input asks for a signature type other than ALL",
    0x6418: "it has a relative time lock, which the board can't show",
    0x6419: "an input is not from this wallet",
    0x641A: "an earlier transaction is missing",
    0x641B: "an earlier transaction does not match: THE AMOUNTS IN THIS PSBT ARE FALSE",
    0x641C: "an output has no address the board can show",
    0x641D: "the amounts are impossible",
    0x641E: "2 to 5 signers, and no more signatures than signers",
    0x641F: "a signer's key is wrong, twice there, or for another network",
    0x6420: "this board's key is not in the wallet",
}


# --- Text forms ------------------------------------------------------------

B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"


def base58check(data):
    data += sha256d(data)[:4]
    n, out = int.from_bytes(data, "big"), ""
    while n:
        n, r = divmod(n, 58)
        out = B58[r] + out
    return "1" * (len(data) - len(data.lstrip(b"\0"))) + out


def descriptor_checksum(text):
    """BIP 380."""
    chars = ("0123456789()[],'/*abcdefgh@:$%{}IJKLMNOPQRSTUVWXYZ&+-.;<=>?!^_|~"
             "ijklmnopqrstuvwxyzABCDEFGH`#\"\\ ")

    def polymod(symbols):
        c = 1
        for v in symbols:
            top = c >> 35
            c = (c & 0x7FFFFFFFF) << 5 ^ v
            for i, g in enumerate((0xF5DEE51989, 0xA9FDCA3312, 0x1BAB10E32D, 0x3706B1677A,
                                   0x644D626FFD)):
                c ^= g if top >> i & 1 else 0
        return c
    symbols, groups = [], []
    for ch in text:
        v = chars.index(ch)
        symbols.append(v & 31)
        groups.append(v >> 5)
        if len(groups) == 3:
            symbols.append(groups[0] * 9 + groups[1] * 3 + groups[2])
            groups = []
    if len(groups) == 1:
        symbols.append(groups[0])
    elif len(groups) == 2:
        symbols.append(groups[0] * 3 + groups[1])
    c = polymod(symbols + [0] * 8) ^ 1
    return "".join("qpzry9x8gf2tvdw0s3jn54khce6mua7l"[c >> 5 * (7 - i) & 31] for i in range(8))


def descriptor(threshold, signers):
    keys = [f"[{s[:4].hex()}/{PATH}]{base58check(s[4:])}/<0;1>/*" for s in signers]
    text = f"wsh(sortedmulti({threshold},{','.join(keys)}))"
    return f"{text}#{descriptor_checksum(text)}"


# --- Transactions and PSBTs ------------------------------------------------

def sha256d(data):
    return hashlib.sha256(hashlib.sha256(data).digest()).digest()


class Reader:
    def __init__(self, data):
        self.data, self.at = data, 0

    def take(self, n):
        out = self.data[self.at:self.at + n]
        if len(out) != n:
            raise SystemExit("cut off: not a whole PSBT or transaction")
        self.at += n
        return out

    def size(self):
        n = self.take(1)[0]
        return n if n < 253 else int.from_bytes(self.take(2 << n - 253), "little")

    def field(self):
        return self.take(self.size())


def size(n):
    for limit, head, length in ((253, b"", 1), (1 << 16, b"\xfd", 2), (1 << 32, b"\xfe", 4)):
        if n < limit:
            return head + n.to_bytes(length, "little")
    raise ValueError(n)


def without_witness(raw):
    """The form whose hash is the transaction's ID.  Also shorter."""
    r = Reader(raw)
    version = r.take(4)
    segwit = raw[4:6] == b"\0\1"
    if segwit:
        r.take(2)
    start = r.at
    inputs = r.size()
    for _ in range(inputs):
        r.take(36), r.field(), r.take(4)
    for _ in range(r.size()):
        r.take(8), r.field()
    body = raw[start:r.at]
    if segwit:
        for _ in range(inputs):
            for _ in range(r.size()):
                r.field()
    lock = r.take(4)
    if r.at != len(raw):
        raise SystemExit("not a transaction: bytes left over")
    return version + body + lock


class Psbt:
    """The records as they are, in order, so that nothing gets lost."""

    def __init__(self, data):
        self.text = not data.startswith(b"psbt\xff")
        if self.text:
            try:
                data = base64.b64decode(b"".join(data.split()), validate=True)
            except ValueError:
                data = b""
        r = Reader(data)
        if data[:5] != b"psbt\xff":
            raise SystemExit("not a PSBT")
        r.take(5)
        self.top = self.read_map(r)
        top = dict(self.top)
        version = int.from_bytes(top.get(b"\xfb", b""), "little")
        self.spent = []  # transaction ID as in the transaction, output number
        if version == 0 and b"\0" in top:
            t = Reader(top[b"\0"])
            t.take(4)
            for _ in range(t.size()):
                self.spent.append((t.take(32), struct.unpack("<I", t.take(4))[0]))
                t.field(), t.take(4)
            inputs, outputs = len(self.spent), t.size()
        elif version == 2 and b"\4" in top and b"\5" in top:
            inputs, outputs = Reader(top[b"\4"]).size(), Reader(top[b"\5"]).size()
        else:
            raise SystemExit("not a PSBT of version 0 or 2")
        self.inputs = [self.read_map(r) for _ in range(inputs)]
        self.outputs = [self.read_map(r) for _ in range(outputs)]
        if r.at != len(data):
            raise SystemExit("not a PSBT: bytes left over")
        self.v2 = version == 2
        try:
            self.tx = self.unsigned_tx() if self.v2 else top[b"\0"]
        except KeyError:
            raise SystemExit("this PSBT lacks a part of its transaction") from None

    def unsigned_tx(self):
        """The transaction that a version 2 PSBT (BIP 370) describes."""
        top, inputs = dict(self.top), [dict(i) for i in self.inputs]
        tx = top[b"\2"] + size(len(inputs))
        for i in inputs:
            self.spent.append((i[b"\x0e"], struct.unpack("<I", i[b"\x0f"])[0]))
            tx += i[b"\x0e"] + i[b"\x0f"] + b"\0" + i.get(b"\x10", b"\xff" * 4)
        tx += size(len(self.outputs))
        for o in map(dict, self.outputs):
            tx += o[b"\3"] + size(len(o[b"\4"])) + o[b"\4"]
        # Inputs may ask for a lock by date (11) or by block (12).
        locked = [i for i in inputs if b"\x11" in i or b"\x12" in i]
        for kind in (b"\x12", b"\x11"):
            if locked and all(kind in i for i in locked):
                return tx + max((i[kind] for i in locked), key=lambda v: v[::-1])
        if locked:
            raise SystemExit("its inputs ask for time locks that exclude each other")
        return tx + top.get(b"\3", b"\0" * 4)

    @staticmethod
    def read_map(r):
        out = []
        while key := r.field():
            out.append((key, r.field()))
        return out

    @staticmethod
    def pack(top, inputs, outputs):
        out = b"psbt\xff"
        for m in [top, *inputs, *outputs]:
            for k, v in m:
                out += size(len(k)) + k + size(len(v)) + v
            out += b"\0"
        return out

    def for_board(self):
        """Without what the board gets separately or doesn't read."""
        # The board reads version 0.  What it needs is the same in both.
        return self.pack([(b"\0", self.tx)],
                         [[(k, v) for k, v in i if k[0] not in (0, 2, *range(0x0E, 0x13))]
                          for i in self.inputs],
                         [[(k, v) for k, v in o if k[0] not in (3, 4)] for o in self.outputs])

    def save(self):
        out = self.pack(self.top, self.inputs, self.outputs)
        return base64.b64encode(out) + b"\n" if self.text else out

    def add_signatures(self, data):
        r = Reader(data)
        for i, records in enumerate(self.inputs):
            key, sig = r.take(33), r.field()
            # Its script names the keys that may sign.
            if key not in dict(records).get(b"\x05", b""):
                raise SystemExit(f"input {i}: the board signed with a key that isn't in its script")
            record = b"\x02" + key
            self.inputs[i] = sorted([x for x in records if x[0] != record] + [(record, sig)])
        if r.at != len(data):
            raise SystemExit("the board sent more signatures than there are inputs")
        # Version 2: say that inputs and outputs can't change any more.
        self.top = [(k, bytes([v[0] & ~3]) if k == b"\6" and v else v) for k, v in self.top]

    def signers(self):
        return min(sum(k[0] == 2 for k, _ in i) for i in self.inputs)


class Earlier:
    """Earlier transactions, from the PSBT, from files or from a node."""

    def __init__(self, psbt, files, node):
        self.psbt, self.node, self.known = psbt, node, {}
        for f in files:
            data = read(f)
            try:
                data = bytes.fromhex(data.decode())
            except ValueError:
                pass
            self.add(data)
        for m in psbt.inputs:
            if b"\0" in dict(m):
                self.add(dict(m)[b"\0"])

    def add(self, raw):
        raw = without_witness(raw)
        self.known[sha256d(raw)] = raw

    def get(self, i):
        txid = self.psbt.spent[i][0]
        if txid not in self.known and self.node:
            self.ask_node(txid[::-1].hex())
        if txid not in self.known:
            raise SystemExit(f"input {i} spends from transaction {txid[::-1].hex()}, which this "
                             "PSBT doesn't contain; add --node or --earlier")
        return self.known[txid]

    def ask_node(self, txid):
        said = ""
        # A wallet knows its own transactions; others need the node's index.
        for question in ("gettransaction", "getrawtransaction"):
            p = subprocess.run([*shlex.split(self.node), question, txid],
                               capture_output=True, text=True, check=False)
            if p.returncode == 0:
                answer = p.stdout.strip()
                self.add(bytes.fromhex(json.loads(answer)["hex"] if answer[:1] == "{" else answer))
                return
            said = p.stderr.strip()
        print(f"the node doesn't have it: {said}", file=sys.stderr)


# --- Device ----------------------------------------------------------------

class Board:
    def __init__(self, transmit):
        self.transmit = transmit

    def send(self, cla, ins, p1, p2, data=b""):
        lc = len(data).to_bytes(2, "big") + data if data else b""
        out, sw = self.transmit(bytes([cla, ins, p1, p2, 0]) + lc + b"\0\0")
        if sw != 0x9000:
            raise SystemExit(ERRORS.get(sw, f"the board refused INS {ins:02X} P1 {p1:02X}: {sw:04X}"))
        return out

    def wallet(self, p1, p2, data=b""):
        return self.send(0x80, INS, p1, p2, data)

    def login(self):
        out, sw = self.transmit(bytes.fromhex("0020008100"))
        if sw == 0x9000:
            return
        pin = getpass.getpass("User PIN: ").encode()
        out, sw = self.transmit(bytes([0, 0x20, 0, 0x81, len(pin)]) + pin)
        if sw & 0xFFF0 == 0x63C0:
            raise SystemExit(f"wrong PIN, {sw & 15} attempts left")
        if sw != 0x9000:
            raise SystemExit(f"PIN refused: {sw:04X}")

    def open(self, key, wallet, proof_file, first=False):
        """Open a registered wallet.  The proof only spares the pages."""
        data = bytes([NETWORKS[wallet["network"]], wallet["threshold"], len(wallet["signers"])])
        data += b"".join(bytes.fromhex(s["key"]) for s in wallet["signers"])
        if not first:
            data += read(proof_file)
        return self.wallet(2, key, data)

    def load(self, psbt, earlier):
        raw = psbt.for_board()
        if len(raw) > MAX_PSBT:
            raise SystemExit(f"this PSBT is too large for the board: {len(raw)} bytes, not {MAX_PSBT}")
        self.wallet(4, 0, len(raw).to_bytes(4, "big"))
        for at in range(0, len(raw), 3000):
            self.wallet(4, 1, raw[at:at + 3000])
        while missing := self.wallet(5, 0):
            tx = earlier.get(missing[0])
            self.wallet(5, 1, missing)
            for at in range(0, len(tx), 3000):
                self.wallet(5, 2, tx[at:at + 3000])
            self.wallet(5, 3)


def connect():
    sys.path.insert(0, str(HERE))
    from pico2hsm.device import Pico2HSM
    dev = Pico2HSM()
    dev.connect()
    dev.select_applet()
    return Board(dev.transmit)


# --- Files -----------------------------------------------------------------

def read(path):
    try:
        with open(path, "rb") as f:
            return f.read()
    except OSError as e:
        raise SystemExit(f"{path}: {e.strerror}") from None


def write(path, data):
    # Never overwrite: these can be the only copy.
    try:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError:
        raise SystemExit(f"{path} exists already") from None
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    print(f"wrote {path}")


def read_json(path, *fields):
    try:
        d = json.loads(read(path))
        if all(f in d for f in fields):
            return d
    except (ValueError, TypeError):
        pass
    raise SystemExit(f"{path}: not the right kind of file")


def signer_file(name, public):
    if len(public) != 82:
        raise SystemExit("the board's answer has the wrong length")
    d = {"name": name, "key": public.hex(),
         "text": f"[{public[:4].hex()}/{PATH}]{base58check(public[4:])}"}
    return json.dumps(d, indent=1).encode() + b"\n"


def make_wallet(name, network, threshold, files):
    signers = [read_json(f, "name", "key") for f in files]
    keys = [bytes.fromhex(s["key"]) for s in signers]
    if not 2 <= threshold <= len(keys) <= 5:
        raise SystemExit(ERRORS[0x641E])
    if len(set(keys)) != len(keys) or any(len(k) != 82 for k in keys):
        raise SystemExit(ERRORS[0x641F])
    return {"name": name, "network": network, "threshold": threshold,
            "signers": [{"name": s["name"], "key": s["key"]} for s in signers],
            "descriptor": descriptor(threshold, keys)}


def words(backup, shares):
    from cryptography.hazmat.primitives import hashes, keywrap
    from cryptography.hazmat.primitives.kdf.hkdf import HKDF
    spec = importlib.util.spec_from_file_location("mldsa_ca", HERE / "mldsa-ca.py")
    ca = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(ca)
    clear = []
    for s in shares:
        key, sep, sealed = s.partition(":")
        if sep:
            phrase = getpass.getpass(f"Passphrase of {key}: ")
            clear.append(ca.unlock_key(read(key), phrase).open(read(sealed)))
        else:
            clear.append(read(s))
    dkek, blob = ca.combine(clear), read(backup)
    if blob[8:10] != b"\xd7\x02":
        raise SystemExit("not a backup of a wallet key")
    if blob[:8] != hashlib.sha256(dkek).digest()[:8]:
        raise SystemExit("this backup needs the shares of another split")
    key = HKDF(hashes.SHA256(), 32, blob[10:42], b"pico2hsm wallet key wrap").derive(dkek)
    try:
        entropy = keywrap.aes_key_unwrap_with_padding(key, blob[42:])[:32]
    except keywrap.InvalidUnwrap:
        raise SystemExit("the backup is damaged") from None
    bits = int.from_bytes(entropy + hashlib.sha256(entropy).digest()[:1], "big")
    listed = (HERE / "../../firmware/src/wallet/english.txt").read_text().split()
    return [listed[bits >> 11 * (23 - i) & 2047] for i in range(24)]


# --- Commands --------------------------------------------------------------

def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def cmd(name, text, key=True, wallet=True):
        p = sub.add_parser(name, help=text)
        if key:
            p.add_argument("--key", type=int, required=True, help="key reference on the board")
        if wallet:
            p.add_argument("--wallet", required=True, help="the .wallet file")
        return p
    for name, text in (("key", "make a new wallet key"), ("signer", "write a key's .signer file again")):
        cmd(name, text, wallet=False).add_argument("--name", required=True)
    p = cmd("wallet", "make a wallet of .signer files", key=False, wallet=False)
    p.add_argument("--name", required=True)
    p.add_argument("--threshold", type=int, required=True, help="signatures needed")
    p.add_argument("--network", choices=NETWORKS, required=True, help="testnet includes signet")
    p.add_argument("files", nargs="+")
    cmd("register", "check a wallet on the board's screen")
    p = cmd("address", "show a receiving address on the board's screen")
    p.add_argument("--index", type=int, required=True)
    p = cmd("sign", "check a PSBT on the board's screen and sign it")
    p.add_argument("file")
    p.add_argument("--out", required=True)
    p.add_argument("--earlier", action="append", default=[], help="an earlier transaction")
    p.add_argument("--node", help="command line that reaches your node")
    p = cmd("words", "the 24 words of a backup; OFFLINE ONLY", key=False, wallet=False)
    p.add_argument("--backup", required=True)
    p.add_argument("--share", action="append", required=True,
                   help="HOLDER.key:SHARE.sealed, or a share in clear")
    a = ap.parse_args(argv)
    say = lambda t: print(t, file=sys.stderr, flush=True)

    if a.cmd == "wallet":
        w = make_wallet(a.name, a.network, a.threshold, a.files)
        write(f"{a.name}.wallet", json.dumps(w, indent=1).encode() + b"\n")
        print(f"descriptor for Bitcoin Core or Sparrow:\n{w['descriptor']}")
        print("next: `register` on every board, and compare the codes on their screens")
        return
    if a.cmd == "words":
        say("Whoever sees these words can use this key.  Is this computer offline, and will it\n"
            "stay offline until it is erased?")
        if input("[yes/no] ") != "yes":
            raise SystemExit("nothing done")
        for i, w in enumerate(words(a.backup, a.share), 1):
            print(f"{i:2} {w}")
        print(f"account path: m/{PATH}")
        return

    # Everything that can be wrong with the files, before anybody presses anything.
    if a.cmd in ("key", "signer") and os.path.exists(f"{a.name}.signer"):
        raise SystemExit(f"{a.name}.signer exists already")
    if a.cmd == "sign":
        if os.path.exists(a.out):
            raise SystemExit(f"{a.out} exists already")
        psbt = Psbt(read(a.file))
        earlier = Earlier(psbt, a.earlier, a.node)
        for i in range(len(psbt.inputs)):
            earlier.get(i)
    if "wallet" in a:
        w = read_json(a.wallet, "network", "threshold", "signers")
    board = connect()
    board.login()
    if a.cmd in ("key", "signer"):
        if a.cmd == "key":
            say("Press APPROVE on the board.")
        public = board.wallet(int(a.cmd == "signer"), a.key)
        write(f"{a.name}.signer", signer_file(a.name, public))
        if a.cmd == "key":
            say("Back this key up before the wallet gets any coins.")
        return

    # One proof for each board and key: its own fingerprint tells which.
    proof = f"{a.wallet}.{board.wallet(1, a.key)[:4].hex()}.proof"
    if a.cmd == "register":
        if os.path.exists(proof):
            raise SystemExit(f"this board has it already ({proof}); delete that file to do it again")
        say("Read the pages on the board.  NEXT turns the page.  Write the check code down from\n"
            "the screen, and compare it with the other boards' screens before you use the wallet.\n"
            "APPROVE on the last page.")
        write(proof, board.open(a.key, w, proof, first=True)[16:])
        return
    if not os.path.exists(proof):
        raise SystemExit("`register` this wallet on this board first")
    board.open(a.key, w, proof)
    if a.cmd == "address":
        say("Compare with the board's screen, then press APPROVE.")
        print(board.wallet(3, 0, a.index.to_bytes(4, "big")).decode())
        return
    board.load(psbt, earlier)
    say("Read every page on the board.  NEXT turns the page.  On the last one, APPROVE signs and\n"
        "NEXT refuses.")
    psbt.add_signatures(board.wallet(6, 0))
    write(a.out, psbt.save())
    print(f"signed by {psbt.signers()} of the {w['threshold']} needed")


if __name__ == "__main__":
    main()
