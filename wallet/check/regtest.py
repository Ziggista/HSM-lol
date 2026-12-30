#!/usr/bin/env python3
"""Real payments on a private Bitcoin test network (regtest), signed by
emulated boards through tools/python/psbt-tool.py.  No real coins, no network.

    regtest.py M N --bitcoin DIR --hsmsim FILE --flash FILE --out DIR [--sparrow COMMAND]

DIR has bitcoind and bitcoin-cli.  The README next door tells how to make the
other two.  `--sparrow` is a command that reads a PSBT with Sparrow's own
library and writes it back: `COMMAND in.psbt out.psbt`
(SparrowFile.java).
"""
import argparse
import base64
import hashlib
import hmac
import importlib.util
import json
import pathlib
import shlex
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from decimal import Decimal

ap = argparse.ArgumentParser()
ap.add_argument("m", type=int), ap.add_argument("n", type=int)
for name in ("bitcoin", "hsmsim", "flash", "out"):
    ap.add_argument(f"--{name}", required=True, type=lambda p: pathlib.Path(p).resolve())
ap.add_argument("--sparrow")
A = ap.parse_args()
TOOLS = pathlib.Path(__file__).resolve().parents[2] / "tools/python"


def module(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), TOOLS / f"{name}.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


tool, ca = module("psbt-tool"), module("mldsa-ca")
OUT, PIN = A.out / f"{A.m}of{A.n}", "648219"
shutil.rmtree(OUT, ignore_errors=True)
OUT.mkdir(parents=True)
NAMES = ["alice", "bob", "carol", "dave", "erin"][:A.n]
START = time.time()


def log(text):
    print(f"{time.time() - START:5.0f} s  {text}", flush=True)


# --- The network ------------------------------------------------------------

DATA = OUT / "bitcoin"
DATA.mkdir()
CLI = [str(A.bitcoin / "bitcoin-cli"), "-regtest", f"-datadir={DATA}", f"-rpcport={18600 + A.n}"]


def rpc(*args, wallet=None):
    args = [a if isinstance(a, str) else json.dumps(a, default=str) for a in args]
    p = subprocess.run([*CLI, *([f"-rpcwallet={wallet}"] if wallet else []), *args],
                       capture_output=True, text=True)
    if p.returncode:
        raise RuntimeError(f"{args[0]}: {p.stderr}")
    try:
        return json.loads(p.stdout, parse_float=Decimal)
    except ValueError:
        return p.stdout.strip()


# --- The boards and the people in front of them -----------------------------

class Board:
    def __init__(self, i):
        self.name, f = NAMES[i], OUT / NAMES[i]
        shutil.copy(A.flash, f"{f}.flash")
        for c in "ab":
            pathlib.Path(f"{f}.{c}").write_bytes(b"\xff" * (1 << 20))
        self.p = subprocess.Popen(
            [A.hsmsim, "-flash", f"{f}.flash", "-seed", str(100 * A.n + i), "-chip-a", f"{f}.a",
             "-chip-b", f"{f}.b"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, text=True)
        self.read()
        self.pages = 0
        self.see("-")  # the page after power on
        aid = bytes.fromhex("E82B0601040181C31F0201")
        self.ok(bytes([0, 0xA4, 4, 0, len(aid)]) + aid)
        setup = bytes.fromhex("80020001") + b"\x81\x06" + PIN.encode() + bytes.fromhex("82083537363231383830")
        self.ok(bytes([0x80, 0x50, 0, 0, len(setup)]) + setup)
        self.say("button off")

    def read(self):
        line = self.p.stdout.readline().strip()
        if not line or line.startswith("fail"):
            raise RuntimeError(f"{self.name}: {line}")
        return line

    def say(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()
        return self.read()

    def transmit(self, apdu):
        r = bytes.fromhex(self.say("apdu " + bytes(apdu).hex()).split()[2])
        return r[:-2], int.from_bytes(r[-2:], "big")

    def ok(self, apdu):
        assert self.transmit(apdu)[1] == 0x9000

    def see(self, keys):
        """What the person presses, a letter for each page (see hsmsim)."""
        self.say(f"user {keys} {OUT / self.name}")
        self.pages += len(keys)

    def picture(self, back=0):
        return pathlib.Path(f"{OUT / self.name}-{self.pages - back}.png").read_bytes()

    def tool(self, keys, *args, fails=None):
        """Run the PC tool; every expected page must have been shown."""
        HERE.board = self
        if keys:
            self.see(keys)
        try:
            tool.main([*map(str, args)])
            assert not fails, "should have failed"
        except SystemExit as e:
            assert fails and fails in str(e), f"{self.name} {args}: {e}"
        shown = self.say(f"user _ {OUT / self.name}").split()
        assert shown == ["ok", str(self.pages)], (self.name, args, shown, self.pages)


HERE = threading.local()
tool.connect = lambda: tool.Board(HERE.board.transmit)
ca.connect = lambda: ca.Hsm(HERE.board.transmit)
tool.getpass.getpass = lambda p: "3537363231383830" if "SO" in p else PIN
POOL = ThreadPoolExecutor(A.n)


def each(boards, f):
    return list(POOL.map(f, boards))


def account_of(words):
    """What any other wallet does with 24 words (BIP 39, BIP 32)."""
    from cryptography.hazmat.primitives import serialization as s
    from cryptography.hazmat.primitives.asymmetric import ec
    n = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
    point = lambda k: ec.derive_private_key(int.from_bytes(k, "big"), ec.SECP256K1()).public_key(
        ).public_bytes(s.Encoding.X962, s.PublicFormat.CompressedPoint)
    seed = hashlib.pbkdf2_hmac("sha512", " ".join(words).encode(), b"mnemonic", 2048)
    i = hmac.new(b"Bitcoin seed", seed, "sha512").digest()
    for step in (48, 1, 0, 2):
        k, c = i[:32], i[32:]
        i = hmac.new(c, b"\0" + k + (step | 1 << 31).to_bytes(4, "big"), "sha512").digest()
        i = ((int.from_bytes(i[:32], "big") + int.from_bytes(k, "big")) % n).to_bytes(32, "big") + i[32:]
    return i[32:] + point(i[:32])


def main():
    each_board = list(ThreadPoolExecutor(A.n).map(Board, range(A.n)))
    log(f"{A.n} boards started")
    f = lambda n: OUT / n
    each(each_board, lambda b: b.tool("a", "key", "--key", 1, "--name", f(b.name)))
    lab = f("lab.wallet")
    tool.main(["wallet", "--name", str(f("lab")), "--threshold", str(A.m), "--network", "regtest",
               *[str(f(n + ".signer")) for n in NAMES]])
    each_board[0].tool("", "sign", "--key", 1, "--wallet", lab, lab, "--out", f("x"), fails="not a PSBT")
    each(each_board, lambda b: b.tool("na", "register", "--key", 1, "--wallet", lab))
    assert len({b.picture() for b in each_board}) == 1
    log("wallet registered; every board shows the same code")

    # Bitcoin Core watches the wallet from the descriptor alone.
    rpc("createwallet", "miner")
    rpc("createwallet", "lab", "true", "true")
    text = json.loads(lab.read_text())["descriptor"]
    assert rpc("getdescriptorinfo", text)["checksum"] == text[-8:]
    done = rpc("importdescriptors", [{"desc": text, "active": True, "timestamp": "now", "range": [0, 99]}],
               wallet="lab")
    assert all(d["success"] for d in done), done
    miner = rpc("getnewaddress", wallet="miner")
    rpc("generatetoaddress", 110, miner)
    address = rpc("getnewaddress", wallet="lab")
    import contextlib, io
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        each_board[-1].tool("a", "address", "--key", 1, "--wallet", lab, "--index", 0)
    assert said.getvalue().strip() == address, (said.getvalue(), address)
    if A.sparrow:
        theirs = subprocess.run([*shlex.split(A.sparrow), text], check=True, capture_output=True, text=True)
        assert theirs.stdout.strip() == address, theirs
    log(f"receiving address on the board's screen is Bitcoin Core's: {address}")

    # Coins to three addresses, one of them out of a payment to many.
    paid = [rpc("sendtoaddress", address, 1, wallet="miner")]
    many = {rpc("getnewaddress", wallet="miner"): "0.001" for _ in range(300)}
    for amount in ("0.5", "0.25"):
        many[rpc("getnewaddress", wallet="lab")] = amount
    paid.append(rpc("sendmany", "", many, wallet="miner"))
    rpc("generatetoaddress", 1, miner)
    assert rpc("getbalance", wallet="lab") == Decimal("1.75")
    sizes = [len(rpc("gettransaction", t, wallet="lab")["hex"]) // 2 for t in paid]
    log(f"1.75 test BTC received in transactions of {sizes} bytes")

    def payment(amount, name):
        to = rpc("getnewaddress", wallet="miner")
        made = rpc("walletcreatefundedpsbt", "[]", [{to: amount}], 0, {"fee_rate": 5}, "true", wallet="lab")
        f(name).write_text(made["psbt"])
        assert made["changepos"] >= 0
        return to

    def confirm(psbt, to, amount):
        final = rpc("finalizepsbt", psbt)
        assert final["complete"]
        tried = rpc("testmempoolaccept", [final["hex"]])[0]
        assert tried["allowed"], tried
        txid = rpc("sendrawtransaction", final["hex"])
        rpc("generatetoaddress", 1, miner)
        assert rpc("gettransaction", txid, wallet="lab")["confirmations"] == 1
        assert rpc("getreceivedbyaddress", to, wallet="miner") == Decimal(amount)
        return txid

    # One after the other, each on the last one's file.
    to = payment("1.6", "one.psbt")
    first = each_board[0]
    pages = "nna"  # what it is, one payment, the total
    first.tool("nnn", "sign", "--key", 1, "--wallet", lab, f("one.psbt"), "--out", f("one-0.psbt"),
               fails="not approved")
    last = "one.psbt"
    for k, b in enumerate(each_board[:A.m]):
        if k:
            assert not rpc("finalizepsbt", f(last).read_text().strip())["complete"]
        b.tool(pages, "sign", "--key", 1, "--wallet", lab, f(last), "--out", f(f"one-{k}.psbt"))
        last = f"one-{k}.psbt"
    # Everybody saw the same payment and the same total.
    assert len({b.picture(1) for b in each_board[:A.m]}) == len({b.picture() for b in each_board[:A.m]}) == 1
    txid = confirm(f(last).read_text().strip(), to, "1.6")
    log(f"payment 1 confirmed, signed one after the other by {', '.join(NAMES[:A.m])}: {txid}")

    # At the same time, by others, without the earlier transactions.
    to = payment("0.1", "two.psbt")
    p = tool.Psbt(f("two.psbt").read_bytes())
    assert p.v2, "Bitcoin Core 32 writes version 2"
    p.inputs = [[r for r in i if r[0] != b"\0"] for i in p.inputs]
    f("two.psbt").unlink(), f("two.psbt").write_bytes(p.save())
    others = each_board[-A.m:]
    others[0].tool("", "sign", "--key", 1, "--wallet", lab, f("two.psbt"), "--out", f("x"), fails="--node")
    node = shlex.join([*CLI, "-rpcwallet=lab"])
    each(others, lambda b: b.tool(pages, "sign", "--key", 1, "--wallet", lab, f("two.psbt"), "--out",
                                  f(f"two-{b.name}.psbt"), "--node", node))
    together = rpc("combinepsbt", [f(f"two-{b.name}.psbt").read_text().strip() for b in others])
    txid = confirm(together, to, "0.1")
    log(f"payment 2 confirmed, signed separately by {', '.join(b.name for b in others)}: {txid}")

    if A.sparrow:
        to = payment("0.01", "three.psbt")
        f("three.bin").write_bytes(base64.b64decode(f("three.psbt").read_text()))
        last = "three.bin"
        for k, b in enumerate(each_board[:A.m]):
            again = f(f"three-sparrow-{k}.psbt")
            subprocess.run([*shlex.split(A.sparrow), f(last), again], check=True)
            b.tool(pages, "sign", "--key", 1, "--wallet", lab, again, "--out", f(f"three-{k}.psbt"),
                   "--node", node)
            last = f"three-{k}.psbt"
        subprocess.run([*shlex.split(A.sparrow), f(last), f("three-done.psbt")], check=True)
        txid = confirm(base64.b64encode(f("three-done.psbt").read_bytes()).decode(), to, "0.01")
        log(f"payment 3 confirmed, its PSBT written by Sparrow's library before and after: {txid}")

    # The last resort: a backup and two of three shares give the words.
    b = each_board[1]
    b.say("button on")
    HERE.board = b
    sys.argv = ["x", "split", "--threshold", "2", "--shares", "3", "--out-prefix", str(f("share"))]
    ca.main()
    sys.argv = ["x", "backup", "--key", "1", "--out", str(f("bob.wrapped"))]
    ca.main()
    words = tool.words(f("bob.wrapped"), [str(f("share1.bin")), str(f("share3.bin"))])
    key = bytes.fromhex(json.loads(f("bob.signer").read_text())["key"])
    assert account_of(words) == key[4 + 13:]
    log("a backup and 2 of 3 shares give 24 words with the same account key")
    for b in each_board:
        b.say("quit")
    log(f"PASS {A.m}-of-{A.n}")


node = subprocess.Popen([A.bitcoin / "bitcoind", "-regtest", f"-datadir={DATA}", f"-rpcport={18600 + A.n}",
                         "-listen=0", "-dnsseed=0", "-fallbackfee=0.0001", "-printtoconsole=0"])
try:
    subprocess.run([*CLI, "-rpcwait", "getblockcount"], check=True, stdout=subprocess.DEVNULL)
    main()
finally:
    node.terminate()
    node.wait()
