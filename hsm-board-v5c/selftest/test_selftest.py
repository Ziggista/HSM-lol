"""selftest.py against a pretend board.  Run: python3 test_selftest.py"""
import re
import tempfile
import unittest

import selftest as s

CHIP = "0123456789ABCDEF01234567"


class Console:
    def __init__(self, change=None, hang=None, chatter=b""):
        self.out, self.change, self.hang = chatter, change or {}, hang

    def write(self, b):
        w = b.decode().strip()
        if w == "RT":
            for name in s.TESTS:
                if name == self.hang:
                    self.report({name: "FAIL"})
                    return
                self.report_line(name, self.change)
            self.finish()
        elif w == "KT":
            self.out += b"KEY 1A row 1, 19 left\r\nDONE KT keys=PASS case=PASS\r\n"
        elif w == "LT":
            self.out += b"LOOK green light\r\nDONE LT\r\n"

    def report_line(self, name, change):
        if name == s.TESTS[0]:
            self.out += f"\r\nSELFTEST 1 HSM5c {CHIP}\r\n".encode()
        w = change.get(name, "PASS")
        if w:
            self.out += f"{w} {name} because\r\n".encode()

    def report(self, change):
        """The watchdog's restart: a fresh report from the top."""
        for n in s.TESTS:
            self.report_line(n, change)
        self.finish()

    def finish(self):
        self.out += b"RESULT whatever\r\n"

    def read(self, n):
        n = min(n, 7)  # arrives in dribs and drabs
        r, self.out = self.out[:n], self.out[n:]
        return r


class Pc:
    def __init__(self, spoil=None, lose=False):
        self.buf, self.spoil, self.lose, self.n = b"", spoil, lose, 0

    def write(self, b):
        self.n += 1
        if self.n == self.spoil:
            b = b[:-1] + bytes([b[-1] ^ 1])
        self.buf += b[:-1] if self.lose else b

    def read(self, n):
        r, self.buf = self.buf[: min(n, 512)], self.buf[min(n, 512):]
        return r


class T(unittest.TestCase):
    def go(self, console=None, pc=None, chip=CHIP, ask=lambda q: True, **k):
        with tempfile.TemporaryDirectory() as d:
            c, got, name = s.run(console or Console(), pc, chip, ask, folder=d, **k)
            with open(name, encoding="utf-8") as f:
                text = f.read()
            self.assertIn(s.verdict(got), text)
            self.assertIn(CHIP, name)
        return s.verdict(got), got

    def test_good(self):
        self.assertEqual(self.go(pc=Pc())[0], "PASS")
        self.assertEqual(self.go(pc=Pc(), keys=True)[0], "PASS")
        # Half of an earlier report still in the pipe.
        self.assertEqual(self.go(Console(chatter=b"L w72 x\r\nRESULT FAIL\r\n"), Pc())[0], "PASS")

    def test_each_failure_shows(self):
        for n in s.TESTS:
            for w in ("FAIL", None):
                v, got = self.go(Console({n: w}), Pc())
                self.assertEqual((v, got[n][0]), ("FAIL", "FAIL"), n)
            self.assertEqual(self.go(Console({n: "SKIP"}), Pc())[0], "NOT FINISHED")

    def test_hang(self):
        v, got = self.go(Console(hang="random"), Pc())
        self.assertEqual((v, got["random"][0], got["w72"][0]), ("FAIL", "FAIL", "PASS"))

    def test_pc_port(self):
        for pc in (None, Pc(spoil=3), Pc(lose=True)):
            self.assertEqual(self.go(pc=pc)[1]["usb-pc"][0], "FAIL")
        self.assertEqual(self.go(pc=Pc(), chip="F" * 24)[0], "FAIL")

    def test_operator(self):
        self.assertEqual(self.go(pc=Pc(), ask=lambda q: "RED" not in q)[0], "FAIL")
        self.assertEqual(self.go(pc=Pc(), ask=None)[0], "NOT FINISHED")

    def test_silent_board(self):
        class Dead:
            write = lambda self, b: None
            read = lambda self, n: b""

        t = iter(range(1000))
        with self.assertRaises(s.Trouble):
            s.Board(Dead(), clock=lambda: next(t)).tests()

    def test_same_names_as_the_firmware(self):
        with open(s.os.path.join(s.HERE, "fw/src/rig.rs"), encoding="utf-8") as f:
            src = f.read()
        self.assertEqual(re.findall(r'self\.step\(\d+, "([^"]+)"', src), s.TESTS)


unittest.main()
