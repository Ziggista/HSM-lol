#!/usr/bin/env python3
"""Whole groups of signer processes, honest and otherwise.  Every signature is checked with OpenSSL.

  cargo build --release -p tmldsa && python3 tests/e2e.py
"""
import concurrent.futures
import hashlib
import itertools
import os
import pathlib
import random
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

from cryptography import x509
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.backends.openssl import backend
from cryptography.hazmat.primitives.asymmetric import mldsa
from cryptography.hazmat.primitives.serialization import load_pem_public_key

HERE = pathlib.Path(__file__).resolve().parent.parent
TOOL = os.environ.get("TMLDSA", str(HERE / "target/release/tmldsa"))
HELLO, START, REPLY, FINISH, CONFIRM, OFFER, COMMIT, REVEAL, SIGN, FLAG, RESPOND = range(1, 12)


class Group:
    """T of N signers, each a process with a folder of its own."""

    def __init__(self, root, t, n, *options):
        self.root, self.t, self.n, self.procs = pathlib.Path(root), t, n, {}
        self.root.mkdir()
        ids = [str(self.root / f"{i}.id") for i in self.all()]
        for i in self.all():
            self.run("init", "--dir", self.dir(i), "--id", ids[i - 1])
        for i in self.all():
            self.run("group", "--dir", self.dir(i), "--threshold", t, "--name", "test", *options, *ids)
            self.serve(i, "--keygen")
        self.key = str(self.root / "group.key")
        start = time.time()
        self.run("keygen", "--dir", self.dir(1), "--out", self.key, *map(self.sock, self.all()))
        self.keygen_time = time.time() - start
        self.gid = pathlib.Path(self.dir(1), "gid").read_bytes().hex()
        self.known = ["--key", self.key, "--gid", self.gid]
        self.pub = load_pem_public_key(self.run("public", *self.known).encode())
        self.count = itertools.count()

    def all(self):
        return range(1, self.n + 1)

    def dir(self, i):
        return str(self.root / f"p{i}")

    def sock(self, i):
        return self.dir(i) + "/sock"

    def run(self, *args, ok=True):
        r = subprocess.run([TOOL, *map(str, args)], capture_output=True, text=True)
        assert (r.returncode == 0) == ok, (args, r.stdout, r.stderr)
        return r.stdout + r.stderr

    def serve(self, i, *flags):
        pathlib.Path(self.sock(i)).unlink(missing_ok=True)
        with open(self.root / f"p{i}.log", "ab") as log:
            self.procs[i] = subprocess.Popen([TOOL, "serve", "--dir", self.dir(i), *flags], stdout=log, stderr=log)
        while not os.path.exists(self.sock(i)):
            assert self.procs[i].poll() is None, (self.root / f"p{i}.log").read_text()
            time.sleep(0.01)

    def stop(self, i):
        self.procs[i].kill()
        self.procs[i].wait()

    def file(self, message):
        path = self.root / f"m{next(self.count)}"
        path.write_bytes(message)
        return str(path)

    def approve(self, signers, path, by=None, *more):
        for i in by or signers:
            self.run("approve", "--dir", self.dir(i), "--signers", ",".join(map(str, signers)), *more, path)

    def sign(self, path, signers, ok=True, socks=None):
        """The signature, tested with OpenSSL, or the refusal."""
        out = path + ".sig"
        pathlib.Path(out).unlink(missing_ok=True)
        said = self.run("sign", *self.known, "--out", out, path, *(socks or map(self.sock, signers)), ok=ok)
        if not ok:
            assert not os.path.exists(out)
            return said
        sig = pathlib.Path(out).read_bytes()
        self.pub.verify(sig, pathlib.Path(path).read_bytes())
        return sig

    def close(self):
        for i in self.procs:
            self.stop(i)


def every_quorum(g):
    """Each set of T signers makes a signature that OpenSSL accepts, on short, empty and long messages."""
    messages = [b"x", b"", os.urandom(1 << 20)]
    for n, s in enumerate(itertools.combinations(g.all(), g.t)):
        path = g.file(messages[n % 3])
        g.approve(s, path)
        sig = g.sign(path, s)
    try:
        g.pub.verify(sig, b"another message")
    except InvalidSignature:
        return f"{n + 1} signer sets"
    raise AssertionError("a signature verified on another message")


def approvals(g):
    """No approval, one missing, another signer set, a changed byte, a used-up and a withdrawn one."""
    s, other = tuple(g.all())[:g.t], tuple(g.all())[-g.t:]
    path = g.file(b"pay 10")
    assert "not approved" in g.sign(path, s, ok=False)
    g.approve(s, path, by=s[1:])
    assert "not approved" in g.sign(path, s, ok=False)
    path = g.file(b"pay 20")
    g.approve(s, path)
    if other != s:
        assert "not approved" in g.sign(path, other, ok=False)
    assert "not approved" in g.sign(g.file(b"pay 21"), s, ok=False)
    g.run("withdraw", "--dir", g.dir(1), "--signers", ",".join(map(str, s)), path)
    assert "not approved" in g.sign(path, s, ok=False)
    path = g.file(b"pay 30")
    tries = ["--tries", 1]
    for _ in range(12):  # a session can fail by chance, and then takes its approval with it
        g.approve(s, path, None, *tries)
        try:
            g.sign(path, s)
            break
        except AssertionError:
            continue
    assert "not approved" in g.sign(path, s, ok=False)
    return "refused"


def twice(g, s):
    """T sockets that lead to T - 1 signers: signer 1 also under a second path."""
    alias = g.root / "alias"
    alias.unlink(missing_ok=True)
    alias.symlink_to(g.sock(1))
    return [g.sock(i) for i in s[:-1]] + [str(alias)]


def too_few(g):
    """The coordinator can't use fewer signers, the same one twice, or a wrong key name."""
    s = tuple(g.all())[:g.t]
    path = g.file(b"few")
    g.approve(s, path)
    assert "needs exactly" in g.sign(path, s, ok=False, socks=[g.sock(1)] * (g.t - 1))
    assert "listed twice" in subprocess.run(
        [TOOL, "sign", *g.known, "--out", path + ".sig", path, *twice(g, s)], capture_output=True, text=True).stderr
    wrong = ["--key", g.key, "--gid", "00" * 64]
    assert "another key name" in g.run("sign", *wrong, "--out", path + ".sig", path, *map(g.sock, s), ok=False)
    return "refused"


def lost(g):
    """N - T signers die: the rest still sign. One comes back from its 32-byte seed and the public key file."""
    dead, rest = tuple(g.all())[g.t:], tuple(g.all())[:g.t]
    for i in dead:
        g.stop(i)
    path = g.file(b"without the lost ones")
    g.approve(rest, path)
    g.sign(path, rest)
    i = dead[0]
    seed = pathlib.Path(g.dir(i), "seed").read_bytes()
    saved = str(g.root / "seed-backup")
    pathlib.Path(saved).write_bytes(seed)
    os.rename(g.dir(i), g.dir(i) + "-lost")
    g.run("init", "--dir", g.dir(i), "--id", g.root / "again.id", "--seed", saved)
    assert "another key name" in g.run("adopt", "--dir", g.dir(i), "--key", g.key, "--gid", "11" * 64, ok=False)
    g.run("adopt", "--dir", g.dir(i), *g.known)
    g.serve(i)
    s = tuple(g.all())[1:g.t] + (i,)
    path = g.file(b"with the restored one")
    g.approve(s, path)
    g.sign(path, s)
    # A stranger's seed opens nothing.
    g.run("init", "--dir", g.root / "stranger", "--id", g.root / "s.id")
    g.run("adopt", "--dir", g.root / "stranger", *g.known, ok=False)
    for i in dead[1:]:
        g.serve(i)
    return f"{len(dead)} lost, 1 restored"


def recv(s, n):
    out = b""
    while len(out) < n:
        x = s.recv(n - len(out))
        if not x:
            raise ConnectionError
        out += x
    return out


def frame(s):
    head = recv(s, 5)
    return head + recv(s, struct.unpack("<I", head[1:])[0])


def order_of_steps(g):
    """A coordinator that skips, repeats or mixes up steps, or sends rubbish, gets nothing from a signer."""
    final = SIGN if g.masked else FLAG
    path = g.file(b"order")
    s = tuple(g.all())[:g.t]
    g.approve(s, path)
    tried = 0
    with socket.socket(socket.AF_UNIX) as c:
        c.connect(g.sock(1))

        def ask(step, body=b""):
            c.sendall(struct.pack("<BI", step, len(body)) + body)
            x = frame(c)
            return x[0] == 0, x[5:]
        assert ask(HELLO)[0]
        for step in (COMMIT, REVEAL, SIGN, FLAG, RESPOND, START, REPLY, FINISH, CONFIRM):
            assert not ask(step, os.urandom(200))[0]
            tried += 1
        # An offer answers one Commit only, and only a well-formed one.
        good, handle = ask(OFFER)
        assert good and not ask(REVEAL, handle)[0] and not ask(COMMIT, handle)[0]
        handle = ask(OFFER)[1]
        assert not ask(COMMIT, handle + bytes(32) + os.urandom(2 + 64 * g.t))[0]
        # A full first step, and then the last step without Reveal; the state is then gone.
        handle = ask(OFFER)[1]
        others = b"".join(os.urandom(64) for _ in range(g.t - 1))
        request = handle + bytes(32) + struct.pack("<H", (1 << g.t) - 1) + handle + others
        good, value = ask(COMMIT, request)
        assert good and not ask(final, handle)[0] and not ask(final, handle)[0]
        handle = ask(OFFER)[1]
        request = handle + bytes(32) + struct.pack("<H", (1 << g.t) - 1) + handle + others
        good, value = ask(COMMIT, request)
        # A Reveal whose list does not hold the signer's own commitment.
        rest = struct.pack("<H", (1 << g.t) - 1) + os.urandom(64 * g.t) + value[64:-64] + b"\0order"
        assert good and not ask(REVEAL, handle + rest)[0]
        # The approved message, a true own commitment, then false seeds from the co-signers.
        handle = ask(OFFER)[1]
        request = handle + bytes(32) + struct.pack("<H", (1 << g.t) - 1) + handle + others
        good, value = ask(COMMIT, request)
        rest = struct.pack("<H", (1 << g.t) - 1) + value[:64] + os.urandom(64 * (g.t - 1)) + value[64:-64] + b"\0order"
        good, seeds = ask(REVEAL, handle + rest)
        assert good
        body = handle + seeds[:48] + os.urandom(48 * (g.t - 1)) + os.urandom(32 * (g.t - 1))
        assert not ask(final, body)[0]
        assert not ask(final, body)[0]
        tried += 9
    return f"{tried} false requests refused"


def meddler(g, seed):
    """Someone on the wire to signer 1 flips one bit of one frame. It never yields a bad signature."""
    rng = random.Random(seed)
    # Requests and replies alternate: Hello, Offer, Commit, Reveal, Sign, and Respond in the small form.
    target = rng.randrange(2, 10 if g.masked else 12)
    path, inner = str(g.root / f"mitm{seed}"), g.sock(1)
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen(1)
    hit = []

    def relay():
        a, _ = server.accept()
        b = socket.socket(socket.AF_UNIX)
        b.connect(inner)
        try:
            for n in itertools.count():
                source, sink = (a, b) if n % 2 == 0 else (b, a)
                x = bytearray(frame(source))
                if n == target and len(x) > 5:
                    x[rng.randrange(5, len(x))] ^= 1 << rng.randrange(8)
                    hit.append(n)
                sink.sendall(x)
        except (ConnectionError, OSError):
            a.close()
            b.close()
    thread = threading.Thread(target=relay, daemon=True)
    thread.start()
    s = tuple(g.all())[:g.t]
    message = g.file(b"meddled %d" % seed)
    g.approve(s, message)
    out = message + ".sig"
    r = subprocess.run([TOOL, "sign", *g.known, "--out", out, message, path, *(g.sock(i) for i in s[1:])],
                       capture_output=True, text=True)
    server.close()
    if r.returncode == 0:
        # A flip in a response that another attempt or session makes good, or in a salt, is harmless.
        g.pub.verify(pathlib.Path(out).read_bytes(), pathlib.Path(message).read_bytes())
    return bool(hit), r.returncode == 0


def meddling(g):
    results = [meddler(g, n) for n in range(40)]
    hits = [x for x in results if x[0]]
    signed = sum(x[1] for x in hits)
    path = g.file(b"after the meddling")
    s = tuple(g.all())[:g.t]
    g.approve(s, path)
    g.sign(path, s)
    return f"{len(hits)} flips: {len(hits) - signed} stopped, {signed} signed all the same and valid"


def speed(g, count=25):
    s, times = tuple(g.all())[:g.t], []
    for n in range(count):
        path = g.file(b"speed %d" % n)
        g.approve(s, path)
        start = time.time()
        g.sign(path, s)
        times.append(time.time() - start)
    return f"{count} signatures, median {sorted(times)[count // 2] * 1000:.0f} ms, key made in {g.keygen_time * 1000:.0f} ms"


def certificates(g):
    """Root, intermediate, leaf and revocation list from the group key, through threshold-ca.py."""
    if not isinstance(g.pub, mldsa.MLDSA65PublicKey):
        return "skipped: certificates are ML-DSA-65"
    s = tuple(g.all())[-g.t:]
    names = ",".join(map(str, s))
    d = g.root

    def ca(*args, out, expect):
        p = subprocess.Popen([sys.executable, HERE / "threshold-ca.py", *map(str, args), *g.known, "--signers", names,
                              "--out", d / out, *map(g.sock, s)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True, env={**os.environ, "TMLDSA": TOOL})
        tbs = d / (out + ".tbs")
        said = ""
        while "press Enter" not in said:
            x = p.stdout.read(1)
            assert x, said
            said += x
        shown = subprocess.run([sys.executable, HERE / "threshold-ca.py", "show", tbs], capture_output=True, text=True)
        assert shown.returncode == 0 and expect in shown.stdout, shown
        assert hashlib.sha256(tbs.read_bytes()).hexdigest() in said
        g.approve(s, tbs)
        rest = p.communicate("\n")[0]
        assert p.returncode == 0, said + rest
        return (d / out).read_bytes()

    root = x509.load_pem_x509_certificate(ca("root", "--cn", "Lab Root", out="root.pem", expect="subject: CN=Lab Root"))
    root.verify_directly_issued_by(root)
    # The leaf and the intermediate have ordinary single keys here.
    def csr(cn, name, san=None):
        key = mldsa.MLDSA65PrivateKey.generate()
        b = x509.CertificateSigningRequestBuilder().subject_name(
            x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, cn)]))
        if san:
            b = b.add_extension(x509.SubjectAlternativeName([x509.DNSName(san)]), False)
        (d / name).write_bytes(b.sign(key, None).public_bytes(one_pem))
    from cryptography.hazmat.primitives.serialization import Encoding
    one_pem = Encoding.PEM
    csr("leaf", "leaf.csr", "leaf.lab.example")
    csr("Issuing", "issuing.csr")
    leaf = x509.load_pem_x509_certificate(ca("issue", "--ca", d / "root.pem", "--csr", d / "leaf.csr", out="leaf.pem",
                                             expect="leaf.lab.example"))
    leaf.verify_directly_issued_by(root)
    mid = x509.load_pem_x509_certificate(ca("intermediate", "--ca", d / "root.pem", "--csr", d / "issuing.csr",
                                            out="issuing.pem", expect="subject: CN=Issuing"))
    mid.verify_directly_issued_by(root)
    crl = x509.load_pem_x509_crl(ca("crl", "--ca", d / "root.pem", "--revoke", d / "leaf.pem", out="ca.crl",
                                    expect=f"revokes {leaf.serial_number:x}"))
    assert crl.is_signature_valid(root.public_key())
    req = x509.load_pem_x509_csr(ca("csr", "--cn", "Group CA", out="group.csr", expect="a request"))
    assert req.is_signature_valid
    return "root, leaf, intermediate, revocation list and request"


CASES = [every_quorum, approvals, too_few, order_of_steps, meddling, speed, certificates, lost]
GROUPS = [("2 of 3", 2, 3, []), ("2 of 3 small", 2, 3, ["--small"]), ("3 of 5", 3, 5, []),
          ("3 of 5 small", 3, 5, ["--small"]), ("2 of 3 ML-DSA-87", 2, 3, ["--level", "87"]),
          ("5 of 5", 5, 5, [])]


def group(root, name, t, n, options):
    lines, g = [], None
    try:
        g = Group(pathlib.Path(root, name.replace(" ", "-")), t, n, *options)
        g.masked = "--small" not in options
        for case in CASES:
            if t == n and case in (lost, meddling):
                continue
            start = time.time()
            lines.append(f"ok    {name}: {case.__name__}: {case(g)} ({time.time() - start:.1f} s)")
            print(lines[-1], flush=True)
    except Exception as e:  # noqa: BLE001 - the report names it
        lines.append(f"FAIL  {name}: {type(e).__name__}: {e} at line {e.__traceback__.tb_lineno}"
                     f" in {CASES[len(lines)].__name__ if g else 'key generation'}")
        import traceback
        lines.append(traceback.format_exc())
    finally:
        if g:
            g.close()
    return lines


def main():
    print(backend.openssl_version_text())
    with tempfile.TemporaryDirectory(prefix="tm") as root, concurrent.futures.ThreadPoolExecutor(4) as pool:
        done = list(pool.map(lambda x: group(root, *x), GROUPS))
    lines = [x for group_lines in done for x in group_lines]
    print("\n".join(x for x in lines if not x.startswith("ok")))
    failed = sum(x.startswith("FAIL") for x in lines)
    print(f"{sum(x.startswith('ok') for x in lines)} passed, {failed} failed")
    sys.exit(failed > 0)


if __name__ == "__main__":
    main()
