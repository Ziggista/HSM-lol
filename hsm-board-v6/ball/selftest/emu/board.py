"""A pretend family 6 board, HSM6B (ball) or HSM6 (100 legs), for the finished
selftest-*.bin: the real program runs on
an emulated Cortex-M7 (Unicorn), and everything around the processor is made up
here from the data sheets, as far as the self-test uses it.

It can't show anything about timing, signal quality, analogue values, USB or
ST's real registers where the data sheet and this file agree on a mistake."""
import hashlib
import os
import re
import struct
import time

from unicorn import (UC_ARCH_ARM, UC_HOOK_CODE, UC_HOOK_MEM_UNMAPPED, UC_HOOK_MEM_WRITE, UC_MODE_MCLASS,
                     UC_MODE_THUMB, Uc, UcError, arm_const as A)

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
TRAMPOLINE = 0x1FF10000
UID = bytes(range(0x10, 0x1C))
GPIO = {0x58020000 + 0x400 * i: p for i, p in enumerate("ABCDEFGHIJKLMNOP")}
TAMP = 0x58004400


def pins(board):
    """{net: 'PA0'} as the firmware has them."""
    src = open(os.path.join(ROOT, "fw/src/pins.rs"), encoding="utf-8").read()
    body = src.split("\npins! {")[{"HSM6B": 1, "HSM6": 2}[board]]
    body = re.sub(r"//.*", "", body.split("\n}")[0])
    return dict(re.findall(r"(\w+) (P[A-P]\d+)", body))


def font():
    src = open(os.path.join(ROOT, "core/src/font.rs"), encoding="utf-8").read()
    return {bytes(int(x, 16) for x in v.split(", ")): k
            for k, v in re.findall(r"b'(.)' => \[((?:0x\w\w(?:, )?){5})\]", src)}


def symbols(board):
    """{mangled name: address} from the built program."""
    e = open(os.path.join(ROOT, "target", board + ".elf"), "rb").read()
    shoff, = struct.unpack_from("<I", e, 32)
    size, n = struct.unpack_from("<2H", e, 46)
    sec = [struct.unpack_from("<10I", e, shoff + i * size) for i in range(n)]
    out = {}
    for h in sec:
        if h[1] == 2:
            names = sec[h[6]][4]
            for o in range(h[4], h[4] + h[5], 16):
                name, value, _, kind = struct.unpack_from("<3IB", e, o)
                out[e[names + name:e.index(b"\0", names + name)].decode()] = value & ~1 if kind & 15 == 2 else value
    return out


def symbol(board, *parts):
    hits = [v for k, v in symbols(board).items() if all(p in k for p in parts)]
    assert len(hits) == 1, (parts, hits)
    return hits[0]


class Restart(Exception):
    pass


# ─── Chips ───────────────────────────────────────────────────────────────────


class M95:
    """A backup chip, M95P32."""

    def __init__(self, board):
        self.b, self.mem, self.status, self.wel, self.busy = board, {}, 0, False, 0
        self.missing, self.selected, self.rx = False, False, b""

    def select(self, on):
        if self.selected and not on:
            self.end()
        self.selected, self.rx = on, b""

    def page(self, a):
        return self.mem.setdefault(a & ~511, bytearray(b"\xff" * 512))

    def byte(self, x):
        if self.missing or not self.selected:
            return 0xFF
        self.rx += bytes([x])
        op, n = self.rx[0], len(self.rx) - 1
        if self.busy > self.b.us and op != 5:
            return 0xFF
        if op == 5 and n:
            return (self.busy > self.b.us) | self.wel << 1 | self.status
        if op == 0x9F and 1 <= n <= 3:
            return (0x20, 0x00, 0x16)[n - 1]
        if op == 3 and n >= 4:
            a = int.from_bytes(self.rx[1:4], "big") + n - 4
            return self.page(a)[a & 511]
        return 0xFF

    def end(self):
        if self.missing or not self.rx or self.busy > self.b.us:
            return
        op, d = self.rx[0], self.rx[1:]
        if op == 6:
            self.wel = True
        elif op == 1 and self.wel:
            if not (self.status & 0x80 and self.b.net("BK_W") == 0):
                self.status = d[0] & 0xFC
                self.busy = self.b.us + 1500
            self.wel = False
        elif op in (2, 0xDB) and self.wel:
            self.wel = False
            if self.status & 0x1C != 0x1C:
                a = int.from_bytes(d[:3], "big")
                assert a == 0x3FFE00, "touches only its last page"
                self.page(a)[:] = d[3:].ljust(512, b"\xff") if op == 2 else b"\xff" * 512
                self.busy = self.b.us + 2000


class Nxp:
    """A blank W72: its ROM loader."""

    def __init__(self, board):
        self.b, self.out, self.rx, self.selected, self.up = board, b"", b"", False, 0
        self.missing = False

    def select(self, on):
        if self.selected and not on and self.rx == b"\x5a\xa6":
            self.out = bytes.fromhex("0000 5aa7 0002 0150 0000 aaea")
        self.selected, self.rx = on, b""

    def byte(self, x):
        if self.b.net("W_RST") == 0 or not self.b.w72_power():
            self.up, self.out = self.b.us + 50_000, b""
        if self.missing or self.b.us < self.up or not self.selected:
            return 0xFF
        self.rx += bytes([x])
        r, self.out = self.out[:1] or b"\0", self.out[1:]
        return r[0] if self.rx[0] != 0x5A else 0


class W25:
    """The 64 MB flash."""

    def __init__(self, board):
        self.b, self.mem, self.wel, self.busy, self.missing = board, {}, False, 0, False

    def command(self, op, a, modes, n, data):
        i, ad, d = modes
        assert i == 1 and ad in (0, 1)
        four = self.b.board == "HSM6B"
        if self.missing:
            return b"\xff" * n
        busy = self.busy > self.b.us
        if op == 5:
            return bytes([busy | self.wel << 1]) * n
        if busy:
            return b"\xff" * n
        if op == 0x9F:
            return bytes([0xEF, 0x40, 0x20])
        if op == 0x35:
            return b"\x02" * n
        if op == 6:
            self.wel = True
        if op in (0x13, 0x6C):
            if four:
                assert d == (1 if op == 0x13 else 3) and self.b.xspi[2].dummy() == (0 if op == 0x13 else 8)
            return bytes(self.mem.get(a + k, 0xFF) for k in range(n))
        if op == 0x21 and self.wel:
            for k in range(a & ~4095, (a & ~4095) + 4096):
                self.mem.pop(k, None)
            self.wel, self.busy = False, self.b.us + 45_000
        if op == (0x34 if four else 0x12) and self.wel:
            assert d == (3 if four else 1) and len(data) == 256
            for k, x in enumerate(data):
                self.mem[a + k] = self.mem.get(a + k, 0xFF) & x
            self.wel, self.busy = False, self.b.us + 700
        return b"\0" * n


class OneLine:
    """That flash on a plain port, as on the 100-leg board."""

    def __init__(self, chip):
        self.chip, self.selected, self.got = chip, False, b""

    def head(self):
        return 5 if self.got[0] in (0x12, 0x13, 0x21) else 1

    def select(self, on):
        self.selected = on
        g, self.got = self.got, b""
        if g and not on and g[0] not in (5, 0x35, 0x9F, 0x13):
            self.got = g
            n, self.got = self.head(), b""
            self.chip.command(g[0], int.from_bytes(g[1:n], "big"), (1, 0, 1), 0, g[n:])

    def byte(self, x):
        if not self.selected:
            return 0xFF
        self.got += bytes([x])
        op, k = self.got[0], len(self.got) - self.head() - 1
        if k < 0 or op not in (5, 0x35, 0x9F, 0x13):
            return 0xFF
        if op == 0x13:
            return self.chip.command(op, int.from_bytes(self.got[1:5], "big") + k, (1, 1, 1), 1, b"")[0]
        return self.chip.command(op, None, (1, 0, 1), k + 1, b"")[k]


class Hyper:
    """The 100-leg board's 8 MB memory: its registers.  Its cells are plain
    memory to the processor (see `Xspi.window`)."""
    SIZE = 8 << 20
    REGS = {0: b"\x0C\x81", 2: b"\x00\x01", 0x1000: b"\x8F\x2F"}

    def __init__(self, board):
        self.b, self.reset, self.missing = board, False, False

    def command(self, op, a, modes, n, data):
        x = self.b.xspi[1]
        assert x.r("dcr1") >> 24 & 7 == 5 and modes == (0, 4, 4) and n == 2 and not data, "reads one register"
        self.check("ccr")
        return None if self.missing else self.REGS[a]

    def check(self, reg):
        x, c = self.b.xspi[1], self.b.xspi[1].r(reg)
        assert c == 4 << 8 | 1 << 11 | 3 << 12 | 4 << 24 | 1 << 27 | 1 << 29, f"{reg} {c:08X}"
        # Twice seven clocks' wait, for writing too, as after power-on.
        assert x.v.get(0x200) == 7 << 16 | 7 << 8 | 1, hex(x.v.get(0x200, 0))

    def window(self, x):
        assert not self.missing
        self.check("ccr")
        self.check("wccr")
        assert x.r("dcr1") >> 24 & 7 == 4, "memory, not registers"
        assert x.r("dcr1") >> 16 & 31 == 22, "8 MB"


class Aps:
    """The 32 MB memory: registers and eight-line data.  On sixteen lines the
    processor sees it as plain memory (see `Xspi.window`)."""
    SIZE = 32 << 20

    def __init__(self, board):
        self.b, self.mr, self.mem, self.reset, self.missing = board, {}, bytearray(1 << 16), False, False

    def command(self, op, a, modes, n, data):
        x = self.b.xspi[1]
        assert modes[0] == modes[1] == 4, "opcode and address on eight lines"
        if self.missing:
            return b"\0" * n
        if op == 0xFF:
            self.mr, self.reset = {0: 0x09, 1: 0x8D, 2: 0xDF, 4: 0x40, 8: 0x01}, True
            return b""
        assert self.reset, "its reset command comes first"
        assert modes[2] == 4 and x.r("ccr") >> 27 & 1 and x.r("ccr") >> 11 & 1, "data and address at double rate"
        if op == 0x40:
            assert x.dummy() == 4 and x.r("ccr") >> 29 & 1
            return bytes([self.mr.get(a, 0)]) * n
        if op == 0xC0:
            assert x.dummy() == 0 and not x.r("ccr") >> 29 & 1 and n == 2
            self.mr[a] = data[0]
            return b""
        assert x.dummy() == 4 and not self.mr[8] & 0x40
        if op == 0x20:
            return bytes(self.mem[a:a + n])
        if op == 0xA0:
            self.mem[a:a + n] = data
            return b""
        raise AssertionError(f"unexpected command {op:02X}")

    def window(self, x):
        """Memory-mapped on sixteen lines."""
        for c in (x.r("ccr"), x.r("wccr")):
            assert (c & 7, c >> 8 & 7, c >> 24 & 7) == (4, 4, 5) and c >> 11 & 1 and c >> 27 & 1 and c >> 29 & 1
            assert c >> 12 & 3 == 3, "32-bit addresses"
        assert (x.r("ir"), x.r("wir")) == (0x20, 0xA0)
        assert (x.r("tcr") & 31, x.r("wtcr") & 31) == (4, 4)
        assert x.r("dcr1") >> 24 & 7 == 6, "the mode that translates addresses"
        assert self.mr.get(8, 0) & 0x40, "the memory itself is on sixteen lines"


class Tca:
    """The light chip, TCA9555."""

    def __init__(self, board):
        self.reg, self.at = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF], 0
        self.grounded = (0, 0x80)

    def write(self, d):
        self.at = d[0]
        for x in d[1:]:
            self.reg[self.at] = x
            self.at ^= 1
        assert self.reg[7] == 0xFF, "port 1 stays an input"

    def read(self, n):
        out = b""
        for _ in range(n):
            p = self.at & 1
            out += bytes([(self.reg[2 + p] | self.reg[6 + p]) & ~self.grounded[p] & 0xFF] if self.at < 2 else [self.reg[self.at]])
            self.at ^= 1
        return out

    def lights(self):
        return ~(self.reg[2] | self.reg[6]) & 0xFF


class Screen:
    """SH1106: 132 columns, 2 to 129 visible."""

    def __init__(self, board):
        self.ram, self.page, self.col, self.on = [bytearray(132) for _ in range(8)], 0, 0, False

    def write(self, d):
        if d[0] == 0x40:
            for x in d[1:]:
                if self.col < 132:
                    self.ram[self.page][self.col] = x
                self.col += 1
            return
        for c in d[1:]:
            if 0xB0 <= c <= 0xB7:
                self.page = c & 7
            elif c < 0x10:
                self.col = self.col & 0xF0 | c
            elif c < 0x20:
                self.col = self.col & 15 | (c & 15) << 4
            elif c in (0xAE, 0xAF):
                self.on = c == 0xAF

    def text(self):
        """Four lines, read back letter by letter; 'WHITE' if all lit."""
        if all(x == 0xFF for p in self.ram for x in p[2:130]):
            return ["WHITE"]
        f, out = font(), []
        for l in range(4):
            s = ""
            for x in range(2, 122, 12):
                g = bytearray(5)
                for c in range(5):
                    w = self.ram[2 * l][x + 2 * c] | self.ram[2 * l + 1][x + 2 * c] << 8
                    for b in range(7):
                        g[c] |= (w >> 2 * b & 1) << b
                s += " " if not any(g) else f.get(bytes(g), "?")
            out.append(s.rstrip())
        return out


class Se05x:
    def __init__(self, board):
        self.b, self.asked = board, False

    def here(self):
        return self.b.net("SE_RST") != 0

    def write(self, d):
        assert d == bytes.fromhex("5acf00377f"), "asks nothing but a restart of its link"
        self.asked = True

    def read(self, n):
        f = bytes([0xA5, 0xEF, 0x23]) + bytes(range(0x23))
        c = 0xFFFF
        for x in f:
            c ^= x
            for _ in range(8):
                c = c >> 1 ^ (0x8408 if c & 1 else 0)
        return (f + struct.pack("<H", c ^ 0xFFFF)).ljust(n, b"\xff")


# ─── The main chip's units ───────────────────────────────────────────────────


class Unit:
    """Registers that hold what is written, unless a subclass knows better."""
    NAMES = {}

    def __init__(self, board, base):
        self.b, self.base, self.v = board, base, {}

    def read(self, off, size):
        return self.v.get(off, 0)

    def write(self, off, size, v):
        self.v[off] = v

    def r(self, name):
        return self.v.get(self.NAMES[name], 0)


class Gpio(Unit):
    def read(self, off, size):
        if off == 0x10:
            p = GPIO[self.base]
            return sum(self.b.level(f"P{p}{i}") << i for i in range(16))
        return self.v.get(off, {0: 0xFFFFFFFF}.get(off, 0))

    def write(self, off, size, v):
        before = self.v.get(0x14, 0)
        if off == 0x18:
            self.v[0x14] = before & ~(v >> 16) | v & 0xFFFF
        else:
            self.v[off] = v
        self.b.selects()

    def mode(self, i):
        return self.v.get(0, 0xFFFFFFFF) >> 2 * i & 3

    def drive(self, i):
        """0, 1, or None for a pin that lets go."""
        if self.mode(i) != 1:
            return None
        o = self.v.get(0x14, 0) >> i & 1
        return None if o and self.v.get(4, 0) >> i & 1 else o

    def pull(self, i):
        return {1: 1, 2: 0}.get(self.v.get(0xC, 0) >> 2 * i & 3) if self.mode(i) != 3 else None


class Rcc(Unit):
    def __init__(self, *a):
        super().__init__(*a)
        self.v[0] = 0x25

    def read(self, off, size):
        v = self.v.get(off, 0)
        if off == 0:
            for on, ready in ((0, 2), (7, 8), (12, 13), (16, 17), (24, 25), (26, 27), (28, 29)):
                ok = v >> on & 1 and not (on == 16 and self.b.no_hse)
                v = v & ~(1 << ready) | ok << ready
            if v >> 24 & 1 and self.v.get(0x28, 0) & 3 == 2 and self.b.no_hse:
                raise AssertionError("runs from a dead crystal")
        if off == 0x10:
            v = v & ~0x38 | (v & 7) << 3
        if off == 0x70:
            v = v & ~2 | (v & 1 and not self.b.no_lse) << 1
        if off == 0x74:
            v = v & ~2 | (v & 1) << 1
        return v

    def write(self, off, size, v):
        if off == 0x130 and v >> 16 & 1:
            v = 0
        if off == 0x70:
            assert self.b.pwr.v.get(0, 0) >> 8 & 1, "backup domain is closed"
            if v >> 16 & 1:
                assert self.b.no_lse, "clears the backup registers"
                self.b.tamp.v.clear()
                v = 1 << 16
        self.v[off] = v


class Pwr(Unit):
    def __init__(self, *a):
        super().__init__(*a)
        self.v[0xC] = 6

    def read(self, off, size):
        v = self.v.get(off, 0)
        return {4: 3, 0x14: v | 2, 0xC: v | (v >> 24 & 1) << 26, 8: v | (v & 1) << 16}.get(off, v)


    def write(self, off, size, v):
        if off == 0xC:
            # Bits 0 to 2: bypass, linear, switching.
            assert v & 7 == (2 if self.b.board == "HSM6" else 4), "the board has no such core supply"
        self.v[off] = v


class Flash(Unit):
    def __init__(self, *a):
        super().__init__(*a)
        self.v[0x10], self.keys = 1, []

    def write(self, off, size, v):
        if off == 4:
            self.keys.append(v)
            if self.keys[-2:] == [0x45670123, 0xCDEF89AB]:
                self.v[0x10] &= ~1
        elif off == 0x10:
            if self.v[0x10] & 1:
                assert v == self.v[0x10] or not v & ~1, "the flash is locked"
            if v >> 5 & 1:
                assert v & 4
                n = v >> 6 & 7
                assert n == 7, "erases only the last sector"
                self.b.uc.mem_write(0x08000000 + n * 0x2000, b"\xff" * 0x2000)
                v &= ~0x20
            self.v[off] = v
        else:
            self.v[off] = v


class Usart(Unit):
    TAKES = (0x24,)

    def __init__(self, *a):
        super().__init__(*a)
        self.out, self.inp = bytearray(), bytearray()

    def read(self, off, size):
        if off == 0x1C:
            return 0xC0 | 0x600000 | bool(self.inp) << 5
        if off == 0x24:
            return self.inp.pop(0) if self.inp else 0
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x28:
            self.out.append(v & 0xFF)
        self.v[off] = v


class Spi(Unit):
    TAKES = (0x30,)

    def __init__(self, board, base, *chips):
        super().__init__(board, base)
        self.chips, self.fifo = chips, []

    def read(self, off, size):
        if off == 0x14:
            return 2 | bool(self.fifo) | 0x1008
        if off == 0x30:
            return self.fifo.pop(0) if self.fifo else 0
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x20:
            assert size == 1
            r = 0xFF
            for c in self.chips:
                r &= c.byte(v)
            self.fifo.append(r)
        self.v[off] = v


class I2c(Unit):
    TAKES = (0x24,)

    def __init__(self, board, base, chips):
        super().__init__(board, base)
        self.chips, self.flags, self.tx, self.rx, self.left, self.to = chips, 0, b"", b"", 0, None

    def deliver(self):
        if self.to and self.tx:
            self.to.write(self.tx)
        self.tx = b""

    def read(self, off, size):
        if off == 0x18:
            return self.flags | 1
        if off == 0x24:
            x, self.rx = self.rx[0], self.rx[1:]
            if not self.rx:
                self.flags = self.flags & ~4 | 0x20
            return x
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 4:
            if v >> 13 & 1:
                self.deliver()
                self.to = self.chips.get(v >> 1 & 0x7F)
                if self.to is not None and not getattr(self.to, "here", lambda: True)():
                    self.to = None
                self.left = v >> 16 & 0xFF
                if self.to is None:
                    self.flags = 0x30
                elif v >> 10 & 1:
                    self.rx = self.to.read(self.left)
                    self.flags = 4
                else:
                    self.flags = 2
            if v >> 14 & 1:
                self.deliver()
                self.flags = self.flags & ~0x42 | 0x20
            v &= ~0x6000
        if off == 0x1C:
            self.flags &= ~v
        if off == 0x28 and self.flags & 2:
            self.tx += bytes([v & 0xFF])
            self.left -= 1
            if not self.left:
                self.flags = self.flags & ~2 | 0x40
        self.v[off] = v


class Xspi(Unit):
    TAKES = (0x50,)
    NAMES = dict(cr=0, dcr1=8, sr=0x20, dlr=0x40, ar=0x48, ccr=0x100, tcr=0x108, ir=0x110, wccr=0x180, wtcr=0x188, wir=0x190)

    def __init__(self, board, base, chip):
        super().__init__(board, base)
        self.chip, self.tc, self.tx, self.rx, self.open = chip, False, None, b"", False

    def dummy(self):
        return self.r("tcr") & 31

    def modes(self):
        c = self.r("ccr")
        return c & 7, c >> 8 & 7, c >> 24 & 7

    def go(self, address):
        mode, m, n = self.r("cr") >> 28 & 3, self.modes(), self.r("dlr") + 1
        if mode == 0 and m[2]:
            self.tx = b""
            return
        d = self.chip.command(self.r("ir"), address, m, n if m[2] else 0, b"")
        if d is None:
            return  # no strobes: the port waits for ever
        if mode == 1 and m[2]:
            self.rx = bytes(d)
        self.tc = True

    def window(self):
        """Memory-mapped: check the set-up once."""
        self.chip.window(self)
        assert self.v.get(0x14) and self.r("cr") >> 3 & 1, "lets it refresh"

    def read(self, off, size):
        if off == 0x20:
            return self.tc << 1 | (self.tx is not None or bool(self.rx)) << 2
        if off == 0x50:
            assert size == 1 and self.rx
            x, self.rx = self.rx[0], self.rx[1:]
            return x
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x50:
            self.tx += bytes([v & 0xFF])
            if len(self.tx) == self.r("dlr") + 1:
                self.chip.command(self.r("ir"), self.r("ar"), self.modes(), len(self.tx), self.tx)
                self.tx, self.tc = None, True
            return
        if off == 0x24:
            self.tc = self.tc and not v & 2
            return
        if off == 0:
            if v & 2:
                v &= ~2
                self.tc = True
            was = self.open
            self.open = v >> 28 & 3 == 3 and bool(v & 1)
            self.v[off] = v
            if self.open and v >> 3 & 1:
                self.window()
            if was != self.open:
                self.b.window(self.open)
            return
        self.v[off] = v
        if self.r("cr") >> 28 & 3 == 3:
            return
        if off == 0x110 and not self.modes()[1]:
            self.go(None)
        if off == 0x48 and self.modes()[1]:
            self.go(v)


class Rng(Unit):
    def read(self, off, size):
        if off == 4:
            return 0 if self.b.no_rng else 1
        if off == 8:
            return int.from_bytes(os.urandom(4), "little") | 1
        return self.v.get(off, 0)


class Hash(Unit):
    def __init__(self, *a):
        super().__init__(*a)
        self.data, self.digest = b"", b"\0" * 32

    def read(self, off, size):
        if off == 0x24:
            return 3
        if 0x310 <= off < 0x330:
            i = off - 0x310
            return int.from_bytes(self.digest[i:i + 4], "big")
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0:
            if v >> 2 & 1:
                assert v >> 17 & 15 == 3 and v >> 4 & 3 == 2, "SHA-256 of bytes"
                self.data, v = b"", v & ~4
        if off == 4:
            self.data += struct.pack("<I", v)
        if off == 8 and v >> 8 & 1:
            n = self.v.get(8, 0) & 31 or v & 31
            d = self.data[:len(self.data) - 4 + n // 8] if n else self.data
            self.digest = hashlib.sha256(d).digest()
            v &= 31
        self.v[off] = v


class Adc(Unit):
    def read(self, off, size):
        cr = self.v.get(8, 0)
        if off == 0:
            return (cr & 1) | (self.v.get("eos", 0) * 12) | 1 << 12
        if off == 0x40:
            return self.b.adc
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 8:
            if v >> 2 & 1:
                self.v["eos"] = 1
            if v & 2:
                v &= ~3
            v &= ~0x80000014
        if off == 0:
            self.v["eos"] = self.v.get("eos", 0) and not v & 12
            return
        self.v[off] = v


class Tim(Unit):
    """Counts microseconds; asks for its interrupt at each half round."""

    def __init__(self, *a):
        super().__init__(*a)
        self.half, self.flags = None, 0

    def read(self, off, size):
        if off == 0x24:
            self.b.tick(5)
            t = self.b.us - self.b.tim0
            if self.half is not None and t >> 15 != self.half:
                self.flags |= 2 if t >> 15 & 1 else 1
                self.b.irq = True
                self.b.uc.emu_stop()
            self.half = t >> 15
            return t & 0xFFFF
        if off == 0x10:
            return self.flags
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x10:
            self.flags &= v
        if off == 0 and v & 1 and not self.v.get(0, 0) & 1:
            self.b.tim0, self.half = self.b.us, 0
        self.v[off] = v


class Rtc(Unit):
    def read(self, off, size):
        self.b.tick(5)
        t = self.b.rtc()
        if off == 8:
            return 255 - t * 256 // 1_000_000 % 256
        if off == 0:
            s = t // 1_000_000 % 86400
            return sum((x // 10 << 4 | x % 10) << 8 * i for i, x in enumerate((s % 60, s // 60 % 60, s // 3600)))
        return self.v.get(off, 0)


class Dog(Unit):
    def write(self, off, size, v):
        if off == 0:
            self.b.fed = self.b.us
            if v == 0xCCCC:
                self.b.dog_on = True


# ─── The board ───────────────────────────────────────────────────────────────


class Board:
    def __init__(self, board="HSM6B", built=None, skip_march=True, **faults):
        # What the board is, and which board its program was built for.
        self.board, self.built = board, built or board
        self.image = open(os.path.join(ROOT, f"selftest-{self.built}.bin"), "rb").read()
        assert len(self.image) <= 56 * 1024
        self.pins = pins(board)
        self.name = {p: n for n, p in self.pins.items()}
        self.us, self.skip_march = 0, skip_march
        self.no_hse = self.no_lse = self.no_rng = False
        self.adc, self.stuck = 1500, {}
        # DIP switches 1 to 8; 1 to 4 join the key board.
        self.switch = [True] * 4 + [False, True, False, False]
        self.keys, self.ok, self.case, self.plug = set(), False, False, False
        self.a, self.bb, self.nxp, self.w25 = M95(self), M95(self), Nxp(self), W25(self)
        self.ram, self.one = (Hyper if board == "HSM6" else Aps)(self), OneLine(self.w25)
        self.tca, self.screen, self.se = Tca(self), Screen(self), Se05x(self)
        self.unplug_lights = self.no_screen = self.no_se = False
        self.flash = bytearray(self.image.ljust(0x10000, b"\xff"))
        self.cell, self.backup, self.bdcr, self.clock0 = True, {}, 0, None
        self.symbols = self.restarts = 0
        self.log = self.all = ""
        for k, v in faults.items():
            assert hasattr(self, k), k
            setattr(self, k, v)
        self.start("power")

    # Starting over

    def start(self, why):
        if why == "power":
            if not self.cell:
                self.backup, self.bdcr, self.clock0 = {}, 0, None
            self.tca, self.screen = Tca(self), Screen(self)
            self.ram.reset = False
        uc = self.uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        uc.ctl_set_cpu_model(A.UC_CPU_ARM_CORTEX_M7)
        uc.mem_map(0, 0x10000)
        uc.mem_map(0x08000000, 0x10000)
        uc.mem_write(0x08000000, bytes(self.flash))
        rom = bytearray(0x1000)
        rom[0x800:0x80C] = UID
        rom[0x80C:0x810] = struct.pack("<I", {"HSM6": 2, "HSM6B": 13}[self.board] << 16)
        rom[0x810:0x812] = struct.pack("<H", 1500)
        uc.mem_map(0x08FFF000, 0x1000)
        uc.mem_write(0x08FFF000, bytes(rom))
        for base, size in ((0x20000000, 0x10000), (0x24000000, 0x72000), (0x30000000, 0x8000), (0x38800000, 0x1000),
                           (TRAMPOLINE, 0x1000), (0xE0000000, 0x1000), (0xE0002000, 0xFE000)):
            uc.mem_map(base, size)
        u = self.units = {}
        for base in GPIO:
            u[base] = Gpio(self, base)
        add = lambda base, c, *x: u.setdefault(base, c(self, base, *x))
        self.rcc, self.pwr = add(0x58024400, Rcc), add(0x58024800, Pwr)
        self.rcc.v[0x130] = {"power": 0xE00000, "button": 0x400000, "dog": 0x4400000}[why]
        self.rcc.v[0x70] = self.bdcr
        add(0x52002000, Flash)
        self.uart = add(0x42001000, Usart)
        add(0x40003800, Spi, self.a), add(0x40003C00, Spi, self.bb), add(0x42005000, Spi, self.nxp)
        one = {} if self.unplug_lights else {0x20: self.tca}
        if not self.no_screen:
            one[0x3C] = self.screen
        add(0x40005400, I2c, one), add(0x40005800, I2c, {} if self.no_se else {0x48: self.se})
        self.xspi = {1: add(0x52005000, Xspi, self.ram)}
        if self.board == "HSM6":
            add(0x42003000, Spi, self.one)
        else:
            self.xspi[2] = add(0x5200A000, Xspi, self.w25)
        add(0x48020000, Rng), add(0x48020400, Hash), add(0x40022000, Adc), add(0x40000000, Tim)
        add(0x58004000, Rtc), add(0x58004800, Dog)
        self.tamp = add(TAMP, Unit)
        self.tamp.v.update(self.backup)
        self.irq, self.dog_on, self.fed, self.tim0, self.same = False, False, self.us, self.us, [None, 0]
        # As real input and output, not as hooks on memory, which is also
        # what Unicorn means these addresses to be.
        for base, size in ((0x40000000, 0x100000), (0x42000000, 0x100000), (0x48000000, 0x100000),
                           (0x52000000, 0x100000), (0x58000000, 0x100000), (0x5C000000, 0x100000), (0xE0001000, 0x1000)):
            uc.mmio_map(base, size, self.on_read, base, self.on_write, base)
        uc.hook_add(UC_HOOK_MEM_WRITE, self.on_flash, begin=0x08000000, end=0x0800FFFF)
        if self.skip_march:
            at = symbol(self.built, "psram", "4pass")
            uc.hook_add(UC_HOOK_CODE, self.no_march, begin=at, end=at)
        self.fault = None
        uc.hook_add(UC_HOOK_MEM_UNMAPPED, self.on_nothing)
        uc.reg_write(A.UC_ARM_REG_C1_C0_2, 0xF << 20)
        uc.reg_write(A.UC_ARM_REG_FPEXC, 0x40000000)
        sp, self.pc = struct.unpack_from("<2I", self.flash)
        uc.reg_write(A.UC_ARM_REG_SP, sp)
        self.error = self.want = None
        self.look = 0
        self.other = {}

    def rtc(self):
        if self.clock0 is None:
            self.clock0 = self.us
        return self.us - self.clock0

    def tick(self, us):
        self.us += us
        if self.dog_on and self.us - self.fed > 10_500_000:
            raise Restart

    # Processor to units

    def guard(self, f, *a):
        """An exception inside a hook would be lost."""
        try:
            return f(*a)
        except (Exception, Restart) as e:  # noqa: BLE001
            self.error = self.error or e
            self.uc.emu_stop()

    def on_read(self, uc, off, size, base):
        at = base + off

        def go():
            # The same question over and over: let time pass.
            if self.same[0] == at:
                self.same[1] += 1
                if self.same[1] > 400:
                    self.tick(100)  # as long as the program's own waiting loop
            else:
                self.same[:] = [at, 0]
            self.tick(1)
            if at == 0xE0001004:
                v = self.us * 400
            else:
                u = self.units.get(at & ~0x3FF)
                v = u.read(at & 0x3FF, size) if u else self.other.get(at, 0)
                # Time for `run` to look around.  Going on after a stop does
                # the same read again, so never where a read takes something.
                if self.us > self.look and at & 0x3FF not in getattr(u, "TAKES", ()):
                    self.look = self.us + 1000
                    uc.emu_stop()
            return v & (1 << 8 * size) - 1
        return self.guard(go) or 0

    def on_write(self, uc, off, size, v, base):
        at = base + off

        def go():
            self.same[0] = None
            self.tick(1)
            u = self.units.get(at & ~0x3FF)
            if u:
                u.write(at & 0x3FF, size, v & (1 << 8 * size) - 1)
            else:
                self.other[at] = v
        self.guard(go)

    def on_flash(self, uc, _, at, size, v, *__):
        def go():
            cr = self.units[0x52002000].v[0x10]
            assert cr & 3 == 2, "writes to flash with the lock closed"
            assert at >= 0x0800E000, "writes over the program"
            assert bytes(uc.mem_read(at, size)) == b"\xff" * size, "writes flash twice"
        self.guard(go)

    def no_march(self, uc, *_):
        """Says 'fine' for one walk over the memory, which takes this emulator
        fifteen seconds.  One test does without this short cut."""
        uc.reg_write(A.UC_ARM_REG_R0, 0)
        uc.reg_write(A.UC_ARM_REG_PC, uc.reg_read(A.UC_ARM_REG_LR))

    def on_nothing(self, uc, kind, at, size, v, _):
        self.fault = f"touches nothing at {at:08X}"
        return False

    def window(self, on):
        """Changing the map from inside a hook crashes Unicorn: `run` does it."""
        self.want = on
        self.uc.emu_stop()

    def set_window(self):
        on, self.want = self.want, None
        if on:
            self.uc.mem_map(0x90000000, self.ram.SIZE)
        else:
            self.uc.mem_unmap(0x90000000, self.ram.SIZE)

    # Wires

    def drive(self, net):
        p = self.pins[net]
        return self.units[next(b for b, q in GPIO.items() if q == p[1])].drive(int(p[2:]))

    def w72_power(self):
        return self.switch[5]

    def low(self):
        """Key wires that are low, as in core/tests/models.rs."""
        s = {n for n in ("COL1", "COL2", "COL3", "ROW1", "ROW2", "ROW3", "ROW4") if self.drive(n) == 0} | {"GND"}
        joins = [(w, f"ROW{r}") for w, r in self.keys]
        if self.plug:
            joins += [("1A", "ROW1"), ("1B", "ROW2"), ("2A", "ROW3"), ("2B", "ROW4"), ("3A", "ROW1")]
        if self.switch[4]:
            joins.append(("3B", "ROW4"))
        while True:
            n = len(s)
            for a, b in joins:
                if a in s or b in s:
                    s |= {a, b}
            for c in "123":
                if c == "3" or self.switch[int(c) - 1]:
                    if f"COL{c}" in s and (c != "3" or self.switch[2]):
                        s.add(c + "A")
                    if c + "B" in s:
                        s.add(f"COL{c}")
            if len(s) == n:
                return s

    def net(self, n):
        """0 or 1, as the board's parts make it."""
        if n in self.stuck:
            return self.stuck[n]
        d = self.drive(n) if n in self.pins else None
        if n[:3] in ("COL", "ROW"):
            return 0 if n in self.low() else 1
        if n == "BTN_OK":
            return 0 if self.ok or self.plug and self.switch[3] else 1
        ground = {"W72_EN": 5, "SET7": 6, "BK_W": 7}
        if n in ground and self.switch[ground[n]] or n == "CASE" and self.case:
            return 0
        if d is not None:
            return d
        if n in ("W_IRQ", "W_RST", "W_CS"):
            return int(self.w72_power())
        if n in ("W_BOOT", "AP_LIT"):
            return 0
        return 1

    def level(self, pin):
        n = self.name.get(pin)
        return self.net(n) if n else 0

    def selects(self):
        plain = ((self.one, "F_CS"),) if self.board == "HSM6" else ()
        for chip, n in ((self.a, "A_CS"), (self.bb, "B_CS"), (self.nxp, "W_CS"), *plain):
            on = self.drive(n) == 0
            if on != chip.selected:
                chip.select(on)

    # What a person sees

    def lamp(self):
        return {0: "green", 1: "red", None: "off"}[self.drive("LED")]

    def approve_lit(self):
        return self.drive("AP_LIT") == 1

    def lights(self):
        return self.tca.lights()

    # Running

    def say(self, text):
        self.uart.inp += text.encode()

    def heard(self):
        t = self.uart.out.decode("ascii", "replace")
        self.uart.out.clear()
        self.log += t
        self.all += t
        return t

    def interrupt(self):
        """The time driver's interrupt, as a call between two instructions."""
        uc = self.uc
        vector = struct.unpack("<I", uc.mem_read(0x08000000 + 4 * (16 + 51), 4))[0]
        saved = uc.context_save()
        uc.reg_write(A.UC_ARM_REG_LR, TRAMPOLINE | 1)
        uc.emu_start(vector | 1, TRAMPOLINE, count=0)
        uc.context_restore(saved)
        self.irq = False

    def run(self, until, limit_s=120):
        """Until `until()` is true, in the board's own seconds."""
        end = self.us + int(limit_s * 1e6)
        uc = self.uc
        while True:
            if until():
                return self
            if self.us > end:
                raise AssertionError("took too long:\n" + self.log + self.heard())
            # Stops come only from reads in `on_read`.  A timed stop can cut an
            # LDRD in half; going on then repeats it with its address already
            # overwritten.  So running into the time limit is final.
            t = time.monotonic()
            try:
                self.uc.emu_start(self.pc | 1, 0xFFFFFFFE, timeout=100_000_000)
            except UcError as e:
                raise AssertionError(f"processor stops at {self.uc.reg_read(A.UC_ARM_REG_PC):08X}: {e}, {self.fault}") from e
            uc = self.uc
            self.pc = uc.reg_read(A.UC_ARM_REG_PC)
            if time.monotonic() - t > 99:
                raise AssertionError(f"stuck near {self.pc:08X}")
            if isinstance(self.error, Restart):
                self.restart("dog")
                continue
            if self.error:
                raise self.error
            if self.want is not None:
                self.set_window()
            if self.irq and not uc.reg_read(A.UC_ARM_REG_PRIMASK) & 1:
                self.interrupt()
                if self.error:
                    raise self.error

    def restart(self, why):
        self.heard()
        self.flash[:] = self.uc.mem_read(0x08000000, 0x10000)
        self.backup = {k: v for k, v in self.tamp.v.items()}
        self.bdcr = self.rcc.v.get(0x70, 0)
        self.restarts += 1
        self.start(why)

    def unplug(self, seconds):
        self.us += int(seconds * 1e6)
        self.restart("power")
