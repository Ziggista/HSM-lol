"""selftest.py against a pretend board and pretend ports.

Run: python3 test_selftest.py"""
import re
import tempfile
import unittest

import selftest as s

CHIP = "0123456789ABCDEF01234567"
HANDS = "lights-seen keys switches case-switch reset-button coin-cell".split()


class World:
    """A board with two cables, and a clock that runs by itself."""

    def __init__(self, change=None, chip=CHIP, number=CHIP, spoil=None, lose=False, no_pc=False, silent=False, chatter=b""):
        self.t, self.out, self.word = 0.0, chatter, b""
        self.state = {n: "PASS" for n in s.TESTS}
        self.state.update({n: "SKIP" for n in HANDS + ["serial-usb", "pc-usb"]})
        self.fixed = change or {}
        self.chip, self.number, self.spoil, self.lose, self.no_pc, self.silent = chip, number, spoil, lose, no_pc, silent
        self.plugged, self.back, self.n = True, 0, 0
        self.todo = list(HANDS)
        self.buf = b""
        self.report()

    def clock(self):
        self.t += 0.05
        return self.t

    def sleep(self, x):
        self.t += x

    def say(self, t):
        if not self.silent:
            self.out += t.encode() + b"\r\n"

    def line(self, n):
        w = self.fixed.get(n, self.state[n])
        if w:
            self.say(f"{w} {n} because")

    def end(self):
        words = {self.fixed.get(n, w) for n, w in self.state.items()}
        v = "FAIL" if "FAIL" in words else "TODO" if "SKIP" in words else "PASS"
        self.say("RESULT " + v)
        self.say("DO " + (self.todo[0] if self.todo and v == "TODO" else ""))

    def report(self):
        self.say("\r\nSELFTEST 2 HSM6B " + self.chip)
        for n in s.TESTS:
            self.line(n)
        self.end()

    def hands(self):
        """The operator, a little later."""
        if not self.todo or self.silent:
            return
        n = self.todo.pop(0)
        if n == "coin-cell":
            self.plugged, self.back = False, self.t + 10
        self.state[n] = "PASS"
        if n in ("reset-button", "coin-cell"):
            self.out = b"" if n == "coin-cell" else self.out[: len(self.out) // 2]
            self.report()
        else:
            self.line(n)
            self.end()

    def console(self):
        if not self.plugged and self.t > self.back:
            self.plugged = True
        return Console(self) if self.plugged else None

    def pc(self):
        return None if self.no_pc or not self.plugged else (Pc(self), self.number)


class Console:
    def __init__(self, w):
        self.w = w

    def write(self, b):
        if not self.w.plugged:
            raise OSError
        assert b == b"RS\r"
        self.w.state["serial-usb"] = "PASS"
        self.w.report()

    def read(self, n):
        w = self.w
        if not w.plugged:
            raise OSError
        r, w.out = w.out[: min(n, 37)], w.out[min(n, 37):]  # in dribs and drabs
        if not r:
            w.t += 0.2
            w.hands()
        return r

    def close(self):
        pass


class Pc:
    def __init__(self, w):
        self.w = w
        w.state["pc-usb"] = "PASS"

    def write(self, b):
        w = self.w
        w.n += 1
        if w.n == w.spoil:
            b = b[:-1] + bytes([b[-1] ^ 1])
        w.buf += b[:-1] if w.lose else b

    def read(self, n):
        r, self.w.buf = self.w.buf[: min(n, 512)], self.w.buf[min(n, 512):]
        return r

    def close(self):
        pass


class T(unittest.TestCase):
    def go(self, **k):
        said = []
        r = s.Run(World(**k), show=said.append)
        try:
            r.follow(patience=60)
        except s.Trouble as e:
            said.append(str(e))
        self.said = said
        if r.watch.chip:
            with tempfile.TemporaryDirectory() as d:
                name = r.save(d)
                with open(name, encoding="utf-8") as f:
                    text = f.read()
            self.assertIn(r.verdict(), text)
            self.assertIn(CHIP, name)
        return r.verdict(), r.results()

    def test_good(self):
        """Through a reset and a pulled cable, to the end."""
        self.assertEqual(self.go()[0], "PASS")
        self.assertTrue(any("waiting for SERIAL" in t for t in self.said))
        self.assertTrue(any("the board says: keys" in t for t in self.said))
        # Half of an earlier report still in the pipe.
        self.assertEqual(self.go(chatter=b"L w72 x\r\nRESULT FAIL\r\n")[0], "PASS")

    def test_each_failure_shows(self):
        for n in s.TESTS:
            for w in ("FAIL", None):
                v, got = self.go(change={n: w})
                self.assertEqual((v, got[n][0]), ("FAIL", "FAIL"), (n, w))
            self.assertEqual(self.go(change={n: "SKIP"})[0], "NOT FINISHED", n)

    def test_pc_port(self):
        for k in (dict(spoil=3), dict(lose=True), dict(number="F" * 24)):
            v, got = self.go(**k)
            self.assertEqual((v, got["pc-usb"][0]), ("FAIL", "FAIL"), k)
        # The board once saw a computer, but this one never found the port.
        v, got = self.go(no_pc=True, change={"pc-usb": "PASS"})
        self.assertEqual((v, got["pc-usb"][0]), ("NOT FINISHED", "SKIP"))

    def test_another_board(self):
        w = s.Watch(show=lambda t: None)
        w.feed(f"SELFTEST 2 HSM6B {CHIP}\r\n".encode())
        with self.assertRaises(s.Trouble):
            w.feed(f"SELFTEST 2 HSM6B {'F' * 24}\r\n".encode())
        with self.assertRaises(s.Trouble):
            s.Watch().feed(f"SELFTEST 1 HSM5c {CHIP}\r\n".encode())
        legs = s.Watch()
        legs.feed(f"SELFTEST 2 HSM6 {CHIP}\r\n".encode())
        self.assertEqual(legs.board, "HSM6")

    def test_silent_board(self):
        self.assertEqual(self.go(silent=True)[0], "FAIL")
        self.assertIn("Nothing happened", self.said[-1])

    def test_same_names_as_the_board(self):
        with open(s.os.path.join(s.HERE, "core/src/list.rs"), encoding="utf-8") as f:
            self.assertEqual(re.findall(r'^    \w+ "([^"]+)" \d "', f.read(), re.M), s.TESTS)

    def test_loader(self):
        c = s.load_command("tool", "COM7", "HSM6")
        self.assertTrue(c[8].endswith("selftest-HSM6.bin"), c)
        answers = iter(["", "what", "N"])
        self.assertEqual(s.which_board(lambda _: next(answers)), "HSM6B")
        self.assertEqual(s.which_board(lambda _: "yes"), "HSM6")
        self.assertEqual(c[1:6], ["-c", "port=COM7", "br=115200", "P=EVEN", "-e"])


if __name__ == "__main__":
    unittest.main()
