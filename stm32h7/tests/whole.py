"""A pretend family 6 ball board for the *finished* loader and firmware: the
programs as they go into the chip run on an emulated Cortex-M7 (Unicorn), and
everything around the processor is made up here from the data sheets, as far
as the two programs use it.  The SE052F is the firmware's own model, and the
W72 its own C code with a pretend enclave (`w72/host`).

It can't show anything about timing, signal quality, analogue values or USB,
nor where the data sheet and this file agree on a mistake.  The idea and many
of the parts are from the board's self-test (hsm-board-v6/ball/selftest/emu).

The memory protection is enforced as the programs set it, in blocks of 4 KB,
and a read that it stops goes to the fault handler as on the chip.  Unicorn
has no notion of a running interrupt, so `mrs r0, ipsr` in `inside_isr` is
answered here.
"""
import collections
import datetime
import hashlib
import importlib.util
import os
import pathlib
import socket
import struct
import subprocess
import time

from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from unicorn import (UC_ARCH_ARM, UC_HOOK_CODE, UC_HOOK_MEM_UNMAPPED, UC_HOOK_MEM_WRITE, UC_MODE_MCLASS, UC_MODE_THUMB,
                     UC_PROT_ALL, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE, Uc, UcError, arm_const as R)
from unicorn.unicorn_const import (UC_ERR_FETCH_PROT, UC_ERR_READ_PROT, UC_ERR_WRITE_PROT, UC_HOOK_MEM_PROT, UC_MEM_FETCH_PROT,
                                   UC_MEM_READ_PROT)

from board import BUILD, IMAGE_AT, STACK, SecureChip

_spec = importlib.util.spec_from_file_location("image_h7", pathlib.Path(__file__).parent / "../image.py")
images = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(images)

TRAMPOLINE = 0x1FF10000
WINDOW = 0x90000000
STACK_AT, PAINT = 0x24020000, b"\xC1"  # as in app/build.rs
CODE, SMALL, MAIN, SLOW = 0, 0x20000000, 0x24000000, 0x30000000  # ITCM, DTCM, AXI, AHB memory
GPIO = {0x58020000 + 0x400 * i: p for i, p in enumerate("ABCDEFGHIJKLMNOP")}
MHZ = 400


def program(elf):
    """What a programmer writes into flash: (address, bytes)."""
    e = elf.read_bytes()
    off, = struct.unpack_from("<I", e, 28)
    size, n = struct.unpack_from("<2H", e, 42)
    parts = [struct.unpack_from("<8I", e, off + i * size) for i in range(n)]
    parts = [(p[3], e[p[1]:p[1] + p[4]]) for p in parts if p[0] == 1 and p[4]]
    first = min(a for a, _ in parts)
    out = bytearray(b"\xff" * (max(a + len(d) for a, d in parts) - first))
    for a, d in parts:
        out[a - first:a - first + len(d)] = d
    return first, bytes(out)


class Restart(Exception):
    pass


# ─── Chips on the board ──────────────────────────────────────────────────────


class M95:
    """A backup chip, M95P32."""

    def __init__(self, board, name):
        self.b, self.name, self.mem, self.status, self.wel, self.busy = board, name, bytearray(b"\xff" * (4 << 20)), 0, False, 0
        self.missing, self.selected, self.rx = False, False, bytearray()
        # What its error correction says of a sector (bits of the safety
        # register), and what it said of the last read.
        self.ailing, self.safety = {}, 0

    def select(self, on):
        if self.selected and not on:
            self.end()
        self.selected, self.rx = on, bytearray()

    def byte(self, x):
        if self.missing or not self.selected:
            return 0xFF
        self.rx.append(x)
        op, n = self.rx[0], len(self.rx) - 1
        if op == 5 and n:
            return (self.busy > self.b.us) | self.wel << 1 | self.status
        if self.busy > self.b.us:
            return 0xFF
        if op == 0x9F and 1 <= n <= 3:
            return (0x20, 0x00, 0x16)[n - 1]
        if op == 0x15 and 1 <= n <= 2:
            return (0, self.safety)[n - 1]
        if op == 3 and n >= 4:
            if n == 4:
                self.safety = self.ailing.get(int.from_bytes(self.rx[1:4], "big") // 4096, 0)
            return self.mem[(int.from_bytes(self.rx[1:4], "big") + n - 4) % len(self.mem)]
        return 0xFF

    def end(self):
        if self.missing or not self.rx or self.busy > self.b.us:
            return
        op, d = self.rx[0], self.rx[1:]
        if op == 6:
            self.wel = True
        elif op == 1 and self.wel:
            # The lock switch holds only the status register.
            if not (self.status & 0x80 and self.b.switch[8]):
                self.status, self.busy = d[0] & 0xFC, self.b.us + 1500
            self.wel = False
        elif op in (2, 0x20) and self.wel:
            self.wel = False
            if self.status & 0x1C:
                return
            a = int.from_bytes(d[:3], "big")
            if op == 2:
                assert (a & 511) + len(d) - 3 <= 512, "runs over the end of a page"
                assert all(m == 0xFF for m in self.mem[a:a + len(d) - 3]), "writes what isn't blank"
                self.mem[a:a + len(d) - 3] = d[3:]
            else:
                self.mem[a & ~4095:(a & ~4095) + 4096] = b"\xff" * 4096
            self.b.written.add(self.name)
            self.busy = self.b.us + 2000


class W25:
    """The 64 MB flash, W25Q512JV; only its first 8 MB exist here."""

    def __init__(self, board, quad=False):
        self.b, self.mem, self.wel, self.busy, self.missing = board, bytearray(b"\xff" * (8 << 20)), False, 0, False
        self.quad, self.by_one, self.by_four = quad, 0, 0

    def command(self, op, a, modes, n, data):
        assert modes[0] == 1 and modes[1] == (a is not None), (op, a, modes)
        if self.missing:
            return b"\xff" * n
        busy, d, slow = self.busy > self.b.us, modes[2], self.b.xspi[2].dummy()
        if op == 5:
            return bytes([busy | self.wel << 1]) * n
        if busy:
            return b"\xff" * n
        if op == 0x9F:
            return bytes([0xEF, 0x40, 0x20])
        if op == 0x35:
            return bytes([self.quad << 1]) * n
        if op == 6:
            self.wel = True
        elif op == 0x31 and self.wel:
            self.quad, self.wel = bool(data[0] & 2), False
        elif op == 0x13:
            assert d == 1 and slow == 0
            self.by_one += n
            return bytes(self.mem[a:a + n])
        elif op == 0x6C:
            assert d == 3 and slow == 8 and self.quad, "four lines aren't switched on"
            self.by_four += n
            return bytes(self.mem[a:a + n])
        elif op == 0x21 and self.wel:
            self.mem[a & ~4095:(a & ~4095) + 4096] = b"\xff" * 4096
            self.wel, self.busy = False, self.b.us + 45_000
            self.b.written.add("flash")
        elif op == 0x12 and self.wel:
            assert d == 1 and (a & 255) + len(data) <= 256, "runs over the end of a page"
            assert all(m == 0xFF for m in self.mem[a:a + len(data)]), "writes what isn't blank"
            self.mem[a:a + len(data)] = data
            self.wel, self.busy = False, self.b.us + 700
            self.b.written.add("flash")
        else:
            assert op in (0xAB, 0x66, 0x99), f"unexpected command {op:02X}"
        return b"\0" * n


class Aps:
    """The 32 MB working memory: its registers.  On sixteen lines the
    processor sees it as plain memory (`Xspi.window`)."""

    def __init__(self, board):
        self.b, self.mr, self.reset, self.missing = board, {}, False, False

    def command(self, op, a, modes, n, data):
        x = self.b.xspi[1]
        assert modes[0] == modes[1] == 4, "instruction and address on eight lines"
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
        assert op == 0xC0 and x.dummy() == 0 and not x.r("ccr") >> 29 & 1 and n == 2
        self.mr[a] = data[0]
        return b""


class Tca:
    """The debug light chip, TCA9555."""

    def __init__(self):
        self.reg, self.at = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF], 0

    def write(self, d):
        self.at = d[0]
        for x in d[1:]:
            self.reg[self.at] = x
            self.at ^= 1
        assert self.reg[7] == 0xFF, "its second port has a grounded leg"

    def read(self, n):
        raise AssertionError("nothing here reads it")

    def lights(self):
        return ~(self.reg[2] | self.reg[6]) & 0xFF


class Screen:
    """SH1106: 132 columns, of which it shows 2 to 129, read like a person
    would: by comparing with the font."""
    FONT = next(pathlib.Path.home().glob(".cargo/registry/src/*/embedded-graphics-0*/fonts/src/8x13B.bdf"))

    def __init__(self):
        self.on, self.page, self.col, self.ram = False, 0, 0, [bytearray(132) for _ in range(8)]
        self.glyphs = {}
        for c in self.FONT.read_text("latin-1").split("STARTCHAR")[1:]:
            words = c[c.index("ENCODING"):c.index("ENDCHAR")].split()
            at = words.index("BBX")
            (w, h, x, y), code = map(int, words[at + 1:at + 5]), int(words[1])
            rows = [int(r, 16) << 8 >> x >> 4 * len(r) for r in words[words.index("BITMAP") + 1:]]
            if 32 <= code < 127:
                self.glyphs[(0,) * (11 - h - y) + tuple(rows) + (0,) * (2 + y)] = chr(code)

    def write(self, d):
        if d[0] == 0x40:
            for x in d[1:]:
                if self.col < 132:
                    self.ram[self.page][self.col] = x
                self.col += 1
            return
        skip = False
        for c in d[1:]:
            if skip:
                skip = False
            elif c in (0xAE, 0xAF):
                self.on = c == 0xAF
            elif 0xB0 <= c < 0xB8:
                self.page = c & 7
            elif c < 0x10:
                self.col = self.col & 0xF0 | c
            elif c < 0x20:
                self.col = self.col & 0xF | (c & 15) << 4
            else:
                skip = c in (0xD5, 0xA8, 0xD3, 0x8D, 0xAD, 0xDA, 0x81, 0xD9, 0xDB)

    def text(self):
        if not self.on:
            return []
        dot = lambda x, y: self.ram[y // 8][2 + x] >> y % 8 & 1  # noqa: E731
        out = []
        for line in range(4):
            out.append("")
            for c in range(16):
                rows = tuple(sum(dot(8 * c + x, 16 * line + 1 + y) << 7 - x for x in range(8)) for y in range(13))
                # The firmware adds a dot to the zero.
                zero = tuple(r & ~0x18 if y in (5, 6) else r for y, r in enumerate(rows))
                out[-1] += self.glyphs.get(rows) or self.glyphs.get(zero, "?")
        return [x.rstrip() for x in out]


class Nxp:
    """The SE052F, over the wires that `SecureChip` listens on."""

    def __init__(self, chip):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(chip.path)

    def take(self, n):
        b = b""
        while len(b) < n:
            got = self.s.recv(n - len(b))
            assert got, "the SE052F's model ended"
            b += got
        return b

    def write(self, d):
        self.s.sendall(b"W" + struct.pack(">H", len(d)) + d)
        return self.take(1) == b"\0"

    def read(self, n):
        self.s.sendall(b"R" + struct.pack(">H", n))
        bad, d = self.take(1), self.take(n)
        return None if bad != b"\0" else d

    def reset(self):
        self.s.sendall(b"Z\0\0")
        self.take(1)


class W72:
    """The signing chip, as its wires see it.  Without power it forgets its
    session, and nothing may feed it through a wire."""
    PINS = [("M", 11), ("M", 12), ("M", 13), ("M", 14), ("M", 8), ("A", 11), ("A", 8)]

    def __init__(self, board):
        cmd = ["cargo", "build", "-q", "-p", "w72-host", "--bin", "w72-model", "--target", "x86_64-unknown-linux-gnu"]
        root = pathlib.Path(__file__).resolve().parents[2]
        subprocess.run(cmd, cwd=root, check=True)
        model = root / "target/x86_64-unknown-linux-gnu/debug/w72-model"
        self.p = subprocess.Popen(["setpriv", "--pdeathsig", "KILL", str(model)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.b, self.selected, self.rx, self.at = board, False, bytearray(), 0
        # What it is about to send, and from when; None: it waits for a frame.
        self.out, self.when, self.held, self.power = None, None, False, False
        self.moved = 0
        self.frames = 0

    def ask(self, what, after_us):
        self.p.stdin.write(what)
        n, = struct.unpack("<I", self.take(4))
        self.out, self.at, self.when = self.take(n), 0, self.b.us + after_us

    def take(self, n):
        b = b""
        while len(b) < n:
            got = self.p.stdout.read(n - len(b))
            assert got, "the W72's model ended"
            b += got
        return b

    def close_life_cycle(self):
        """As its owner does on the bench, before it is paired."""
        self.p.stdin.write(b"C")

    def waiting(self):
        return self.out is not None and self.b.us >= self.when

    def ready(self):
        """Pulled up on the board: high too while the chip has not started."""
        if not self.power or self.held or self.out is None and self.when is None:
            return 1
        # It lets READY go low first, once it runs.
        return int(self.waiting())

    def wires(self, drive):
        power = self.b.switch[6]
        # Just after the switch has moved, the firmware hasn't seen it yet.
        if power != self.power:
            self.power, self.out, self.when, self.selected = power, None, None, False
            self.moved = self.b.us
        pins = {p: drive(*p) for p in self.PINS}
        assert pins["A", 11] != 1, "its reset is never driven high"
        assert pins["A", 8] is None, "READY is the W72's to drive"
        if not power:
            if self.b.us - self.moved > 200_000:
                fed = [p for p, v in pins.items() if v or self.b.handed(*p)]
                assert not fed, f"feeds the W72 through {fed}"
            return
        held = pins["A", 11] == 0
        if self.held and not held:
            assert pins["M", 8] == 0, "starts in its own loader"
            self.selected = False
            self.ask(b"R", 20_000)
        self.held = held
        on = pins["M", 12] == 0 and not held
        if on != self.selected:
            if on:
                self.b.wired(*Spi.WIRES[0x42005000])
                self.rx, self.at, self.sends = bytearray(), 0, self.waiting()
            self.selected = on
            if not on:
                self.end()

    def byte(self, x):
        if not self.selected:
            return 0xFF
        self.rx.append(x)
        if self.sends and self.at < len(self.out):
            self.at += 1
            return self.out[self.at - 1]
        return 0

    def end(self):
        if self.sends:
            self.out = None
        elif self.when is not None and self.rx:
            self.frames += 1
            self.ask(b"F" + struct.pack("<I", len(self.rx)) + self.rx, 30_000)


# ─── The main chip's units ───────────────────────────────────────────────────


class Unit:
    """Registers that hold what is written, unless a subclass knows better."""
    NAMES, TAKES = {}, ()
    COUNTED = False  # the programs count how often they ask, not for how long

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
            return sum(self.b.level(GPIO[self.base], i) << i for i in range(16))
        return self.v.get(off, 0xFFFFFFFF if off == 0 else 0)

    def write(self, off, size, v):
        if off == 0x18:
            self.v[0x14] = self.v.get(0x14, 0) & ~(v >> 16) | v & 0xFFFF
        else:
            self.v[off] = v
        self.b.wires()

    def drive(self, i):
        """0, 1, or None for a pin that lets go."""
        if self.v.get(0, 0xFFFFFFFF) >> 2 * i & 3 != 1:
            return None
        o = self.v.get(0x14, 0) >> i & 1
        return None if o and self.v.get(4, 0) >> i & 1 else o

    def function(self, i):
        return self.v.get(0x20 + 4 * (i // 8), 0) >> 4 * (i % 8) & 15 if self.v.get(0, 0xFFFFFFFF) >> 2 * i & 3 == 2 else None


class Rcc(Unit):
    def read(self, off, size):
        v = self.v.get(off, 0x25 if off == 0 else 0)
        if off == 0:
            for on, ready in ((0, 2), (7, 8), (12, 13), (16, 17), (24, 25), (26, 27), (28, 29)):
                v = v & ~(1 << ready) | (v >> on & 1) << ready
            v &= ~(self.b.no_hse << 17)
        if off == 0x10:
            v = v & ~0x38 | (v & 7) << 3
        if off == 0x70:
            v = v & ~2 | (v & 1) << 1
        if off == 0x74:
            v = v & ~2 | (v & 1) << 1
        return v

    def write(self, off, size, v):
        if off == 0x130 and v >> 16 & 1:
            v = 0
        if off == 0x13C and v >> 29 & 3 == 3:
            self.b.slow_on = True
        self.v[off] = v


class Pwr(Unit):
    def read(self, off, size):
        v = self.v.get(off, 6 if off == 0xC else 0)
        return {4: 3, 0x14: v | 2, 0xC: v | (v >> 24 & 1) << 26, 8: v | (v & 1) << 16}.get(off, v)

    def write(self, off, size, v):
        if off == 0xC:
            assert not v & 2, "two regulators on one wire"
        self.v[off] = v


class Flash(Unit):
    """The chip's own, and its option bytes."""

    def __init__(self, *a):
        super().__init__(*a)
        self.v[0x10], self.v[0x104], self.keys = 1, 1, []
        self.v.update(self.b.options)
        self.v[0x26C] = self.v[0x268]

    def write(self, off, size, v):
        if off == 4:
            self.keys.append(v)
            if self.keys[-2:] == [0x45670123, 0xCDEF89AB]:
                self.v[0x10] &= ~1
            return
        if off == 0x10:
            if self.v[0x10] & 1:
                assert not v & ~1, "the flash is locked"
            if v >> 5 & 1:
                assert v & 4
                n = v >> 6 & 7
                assert n < 6 if self.b.filling else n >= 6, "erases the loader"
                self.b.uc.mem_write(0x08000000 + n * 0x2000, b"\xff" * 0x2000)
                v &= ~0x20
        if self.b.filling and off in (0x100, 0x104, 0x26C):
            return self.option(off, v)
        assert off < 0x18 or off in (0x28,), f"writes an option or lock register, {off:X}"
        self.v[off] = v


    def option(self, off, v):
        """The one option word that a program here may change."""
        if off == 0x100:
            self.keys.append(v)
            if self.keys[-2:] == [0x08192A3B, 0x4C5D6E7F]:
                self.v[0x104] = 0
            return
        assert not self.v[0x104] & 1, "the option bytes are locked"
        if off == 0x26C:
            assert self.v[0x104] & 2, "nothing says that options change"
            assert not v & ~0x3FF and not v & 0x44, "reserved bits"
            # How the memory is shared out changes at the next start.
            self.b.options[0x268] = self.v[0x268] = v
        self.v[off] = v


class Spi(Unit):
    TAKES = (0x30,)
    WIRES = {0x40003800: (5, "B13", "B14", "B15"), 0x40003C00: (6, "C10", "C11", "C12"),
             0x42005000: (5, "M11", "M13", "M14")}

    def __init__(self, board, base, chip):
        super().__init__(board, base)
        self.chip, self.fifo, self.out = chip, [], []

    def read(self, off, size):
        if off == 0x14:
            return 2 | bool(self.fifo) | 0x1008
        if off == 0x30:
            return self.fifo.pop(0) if self.fifo else 0
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x20:
            assert size == 1 and self.v.get(0, 0) & 1, "the port is off"
            # Off between two transfers, it must still hold its wires.
            assert self.v.get(0xC, 0) >> 31, "lets go of its wires"
            self.out.append(v)
        self.v[off] = v
        if off == 0 and not v & 1:
            self.fifo, self.out = [], []
            self.v[0] = v & ~0x200
        if self.v.get(0, 0) & 0x200:
            self.fifo += map(self.chip.byte, self.out)
            self.out = []


class I2c(Unit):
    TAKES = (0x24,)

    def __init__(self, board, base, chips):
        super().__init__(board, base)
        self.chips, self.flags, self.tx, self.rx, self.left, self.to, self.more = chips, 0, b"", b"", 0, None, False

    def deliver(self):
        if self.to is not None and self.tx:
            ok = self.to.write(self.tx)
            if ok is False:
                self.flags |= 0x10
        self.tx = b""

    def done(self):
        """All the bytes asked for have passed."""
        self.flags = self.flags & ~6 | (0x80 if self.more else 0x20 if self.v.get(4, 0) >> 25 & 1 else 0x40)

    def read(self, off, size):
        if off == 0x18:
            return self.flags | 1
        if off == 0x24:
            x, self.rx = self.rx[0], self.rx[1:]
            self.left -= 1
            if not self.left:
                self.done()
            return x
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 4:
            n, self.more = v >> 16 & 0xFF, bool(v >> 24 & 1)
            if v >> 13 & 1:
                self.b.wired(4, *(("B6", "B7") if self.base == 0x40005400 else ("B10", "B11")))
                self.deliver()
                self.to, self.left = self.chips.get(v >> 1 & 0x7F), n
                self.flags = 2
                if self.to is None:
                    self.flags = 0x30
                elif v >> 10 & 1:
                    self.rx = self.to.read(n)
                    self.flags = 4 if self.rx is not None else 0x30
            elif self.flags & 0x80 and not v >> 14 & 1:
                self.left, self.flags = n, 4 if v >> 10 & 1 else 2
                if v >> 10 & 1:
                    self.rx = self.to.read(n)
            if v >> 14 & 1:
                self.deliver()
                self.flags = self.flags & ~0xC2 | 0x20
            v &= ~0x6000
        if off == 0x1C:
            self.flags &= ~v
        if off == 0x28 and self.flags & 2:
            self.tx += bytes([v & 0xFF])
            self.left -= 1
            if not self.left:
                if v is not None and self.v.get(4, 0) >> 25 & 1 and not self.more:
                    self.deliver()
                self.done()
        self.v[off] = v


class Xspi(Unit):
    TAKES = (0x50,)
    NAMES = dict(cr=0, dcr1=8, sr=0x20, dlr=0x40, ar=0x48, ccr=0x100, tcr=0x108, ir=0x110, wccr=0x180, wtcr=0x188, wir=0x190)

    def __init__(self, board, base, chip):
        super().__init__(board, base)
        self.chip, self.tc, self.tx, self.rx, self.at, self.open = chip, False, None, b"", 0, False

    def dummy(self):
        return self.r("tcr") & 31

    def modes(self):
        c = self.r("ccr")
        return c & 7, c >> 8 & 7, c >> 24 & 7

    def go(self, address):
        mode, m, n = self.r("cr") >> 28 & 3, self.modes(), self.r("dlr") + 1
        if address is not None:
            assert self.r("ccr") >> 12 & 3 == 3, "32-bit addresses"
        if mode == 0 and m[2]:
            self.tx = b""
            return
        d = self.chip.command(self.r("ir"), address, m, n if m[2] else 0, b"")
        if mode == 1 and m[2]:
            self.rx, self.at = bytes(d), 0
        self.tc = True

    def window(self):
        """Memory-mapped on sixteen lines: check the set-up once."""
        for c in (self.r("ccr"), self.r("wccr")):
            assert (c & 7, c >> 8 & 7, c >> 24 & 7) == (4, 4, 5) and c >> 11 & 1 and c >> 27 & 1 and c >> 29 & 1
            assert c >> 12 & 3 == 3, "32-bit addresses"
        assert (self.r("ir"), self.r("wir")) == (0x20, 0xA0)
        assert (self.r("tcr") & 31, self.r("wtcr") & 31) == (4, 4)
        assert self.r("dcr1") >> 24 & 7 == 6, "the mode that translates addresses"
        assert self.chip.mr.get(8, 0) & 0x40, "the memory itself is on sixteen lines"
        assert self.v.get(0x14) and self.v.get(0x130) and self.r("cr") >> 3 & 1, "lets it refresh"

    def read(self, off, size):
        if off == 0x20:
            return self.tc << 1 | (self.tx is not None or self.at < len(self.rx)) << 2
        if off == 0x50:
            assert self.at + size <= len(self.rx), "reads more than it asked for"
            x = int.from_bytes(self.rx[self.at:self.at + size], "little")
            self.at += size
            return x
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x50:
            self.tx += v.to_bytes(size, "little")
            if len(self.tx) == self.r("dlr") + 1:
                self.chip.command(self.r("ir"), self.r("ar") if self.modes()[1] else None, self.modes(), len(self.tx), self.tx)
                self.tx, self.tc = None, True
            return
        if off == 0x24:
            self.tc = self.tc and not v & 2
            return
        self.v[off] = v
        if off == 0:
            was, self.open = self.open, v >> 28 & 3 == 3 and bool(v & 1)
            if self.open and not was:
                self.window()
                self.b.working = True
            return
        if self.r("cr") >> 28 & 3 == 3:
            return
        if off == 0x110 and not self.modes()[1]:
            self.go(None)
        if off == 0x48 and self.modes()[1]:
            self.go(v)


class Rng(Unit):
    COUNTED = True

    def read(self, off, size):
        if off == 0x3F4:
            return self.b.rng_version
        if off == self.b.rng_forgets:
            return 0
        if off == 4:
            return 0x44 if self.b.no_rng else 1  # its seed is no good
        if off == 8:
            assert self.v.get(0, 0) & ~4 == 0x08F01E00 and (self.v.get(0x10), self.v.get(0xC)) == (0x6A92, 0x2F83F), "as in the certificate"
            return int.from_bytes(os.urandom(4), "little") | 1
        return self.v.get(off, 0)


class Saes(Unit):
    """AES with a key from the program; the hidden key is here a made-up
    function of the chip's own number."""
    TAKES = (0xC,)

    def __init__(self, *a):
        super().__init__(*a)
        self.inp, self.out = [], []

    def read(self, off, size):
        if off == 4:
            return 0x80
        if off == 0x304:
            return bool(self.out)
        if off == 0xC:
            return self.out.pop(0)
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 8:
            cr = self.v.get(0, 0)
            hidden = cr >> 28 & 7
            assert cr & 1 and hidden in (0, 1) and cr >> 18 & 1, "256 bits"
            self.inp.append(v)
            if len(self.inp) == 4:
                if hidden:
                    d = hashlib.sha256(struct.pack(">I4I", self.b.number, *self.inp)).digest()
                else:
                    key = [self.v[0x10 + 4 * i + (0x10 if i > 3 else 0)] for i in range(8)]
                    e = Cipher(algorithms.AES(struct.pack(">8I", *key[::-1])), modes.ECB()).encryptor()
                    d = e.update(struct.pack(">4I", *self.inp))
                if self.b.bad_aes:
                    d = bytes([d[0] ^ 1]) + d[1:]
                self.inp, self.out = [], list(struct.unpack_from(">4I", d))
        self.v[off] = v


class Tim(Unit):
    """TIM2 as the time driver uses it: microseconds, and alarms."""

    def __init__(self, *a):
        super().__init__(*a)
        self.flags, self.t0, self.seen = 0, self.b.us, 0

    def now(self):
        return self.b.us - self.t0 if self.v.get(0, 0) & 1 else 0

    def look(self):
        """Half a round, and each alarm's moment."""
        t, bits = self.now(), self.BITS
        for ch in range(1, 5):
            at, span = self.v.get(0x30 + 4 * ch, 0), 1 << bits
            hit = (self.seen - at) // span < (t - at) // span
            self.flags |= hit << ch
        if self.seen >> bits < t >> bits:
            self.flags |= 1
        self.seen = t
        return self.flags & self.v.get(0xC, 0) & 0x1F

    BITS = 16  # as the time driver uses it, whatever the unit can do

    def read(self, off, size):
        self.look()
        if off == 0x24:
            return self.now() & (1 << self.BITS) - 1
        if off == 0x10:
            return self.flags
        return self.v.get(off, 0)

    def write(self, off, size, v):
        self.look()
        if off == 0x10:
            self.flags &= v
        if off == 0 and v & 1 and not self.v.get(0, 0) & 1:
            self.t0, self.seen = self.b.us, 0
        if off == 0x14:
            self.flags |= v & (0x1E if self.v.get(0, 0) & 4 else 0x1F)
        self.v[off] = v


class Dog(Unit):
    def write(self, off, size, v):
        if off == 0:
            self.b.fed = self.b.us
            self.b.reds.append(None)
            if v == 0xCCCC:
                self.b.dog_on = True
            return
        self.v[off] = v


class Sbs(Unit):
    UP = [0xB4, 0x51, 0x8A, 0x6F]

    def __init__(self, *a):
        super().__init__(*a)
        self.level = 1

    def read(self, off, size):
        return self.UP[self.level] if off == 0x14 else self.v.get(off, 0)

    def write(self, off, size, v):
        assert off != 0x110, "the pins' tuning and high speed stay off"
        if off == 0x10 and v & 0xFF == 0x6A:
            self.level = min(3, self.level + 1)
            if self.level == 2:
                self.b.hide = True
        self.v[off] = v


class Tamp(Unit):
    def read(self, off, size):
        if off == 0x30 and self.b.case and self.v.get(0, 0) & 1:
            return 1
        return self.v.get(off, 0)


class Usart(Unit):
    """USART1 and a terminal program at the other end, at 115200 baud."""
    TAKES = (0x24,)
    BYTE_US = 87

    def __init__(self, *a):
        super().__init__(*a)
        self.fifo, self.lost, self.next = [], False, 0

    def look(self):
        """Bytes come at their own pace, wanted or not."""
        b, on = self.b, self.v.get(0, 0) & 5 == 5
        while on and b.typed and b.us >= self.next:
            if len(self.fifo) < 16:
                self.fifo.append(b.typed.pop(0))
            else:
                b.typed.pop(0)
                self.lost = True
            self.next = max(self.next, b.us - 1200) + self.BYTE_US
        return (bool(self.fifo) or self.lost) and self.v.get(0, 0) >> 5 & 1

    def read(self, off, size):
        if off == 0x1C:
            self.look()
            return 0xC0 | bool(self.fifo) << 5 | self.lost << 3
        if off == 0x24:
            return self.fifo.pop(0)
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0 and v & 1:
            assert abs(100_000_000 / 115_200 / self.v[0xC] - 1) < 0.01 and not v >> 15 & 1, "the wrong speed"
            assert self.b.units[0x58024400].v.get(0x54, 0) & 7 == 0, "counts from another clock"
            self.b.wired(7, "A9", "A10")
        if off == 0x20:
            self.lost = self.lost and not v & 8
        if off == 0x28:
            self.b.said += bytes([v & 0xFF])
        self.v[off] = v


class Rtc(Unit):
    """The calendar; it lives in the backup domain (`Board.calendar`)."""
    KEYS = [0xCA, 0x53]

    def __init__(self, *a):
        super().__init__(*a)
        self.keys, self.init, self.new = [], False, {}

    def now(self):
        t, at = self.b.calendar
        t += datetime.timedelta(microseconds=self.b.us - at)
        bcd = lambda n: n // 10 << 4 | n % 10  # noqa: E731
        return bcd(t.hour) << 16 | bcd(t.minute) << 8 | bcd(t.second), \
            bcd(t.year % 100) << 16 | t.isoweekday() << 13 | bcd(t.month) << 8 | bcd(t.day)

    def read(self, off, size):
        if off in (0, 4):
            return self.now()[off // 4] if self.b.calendar else 0
        if off == 0xC:
            return bool(self.b.calendar) << 4 | self.init << 7 | self.init << 6
        return self.v.get(off, 0)

    def write(self, off, size, v):
        if off == 0x24:
            self.keys.append(v & 0xFF)
            return
        assert self.keys[-2:] == self.KEYS, "the calendar is write-protected"
        if off == 0xC:
            bdcr = self.b.units[0x58024400].v.get(0x70, 0)
            assert bdcr & 1 and bdcr >> 8 & 3 == 1 and bdcr >> 15 & 1, f"doesn't run on its crystal: {bdcr:X}"
            if self.init and not v & 0x80:
                assert self.v[0x10] == 127 << 16 | 255, "one second isn't a second"
                n = [self.new[4] >> 16, self.new[4] >> 8 & 0x1F, self.new[4], self.new[0] >> 16, self.new[0] >> 8, self.new[0]]
                assert self.new[4] >> 13 & 7, "no day of the week"
                n = [(x & 0xFF) // 16 * 10 + (x & 15) for x in n]
                self.b.calendar = datetime.datetime(2000 + n[0], *n[1:]), self.b.us
            self.init = bool(v & 0x80)
        if off in (0, 4, 0x10):
            assert self.init
            self.new[off] = v
        self.v[off] = v


class Core(Unit):
    """The processor's own registers, as far as they matter here."""

    def __init__(self, *a):
        super().__init__(*a)
        self.v[0xD94] = 0

    def read(self, off, size):
        if off == 0xD90:
            return 0x1000
        if off in (0xD9C, 0xDA0):
            return self.b.regions.get(self.v.get(0xD98, 0), (0, 0))[off == 0xDA0]
        return self.v.get(off, 0)

    def write(self, off, size, v):
        b = self.b
        if 0x100 <= off < 0x180:
            self.v[off] = self.v.get(off, 0) | v
            return
        if off == 0xF00:
            b.pending.add(v & 0x1FF)
            return
        if 0x200 <= off < 0x220:
            b.pending |= {(off - 0x200) * 8 + i for i in range(32) if v >> i & 1}
            return
        if off == 0xD0C and v >> 16 == 0x5FA and v & 4:
            raise Restart("itself")
        if off == 0xD08:
            assert v % 1024 == 0, "a vector table must be aligned to its size"
        if off in (0xD28, 0xD2C):  # what is written is taken back
            self.v[off] = self.v.get(off, 0) & ~v
            return
        if off in (0xD94, 0xD9C, 0xDA0):
            # The last two are those of the region that 0xD98 names.
            n = self.v.get(0xD98, 0)
            base, is_ = b.regions.get(n, (0, 0))
            if off == 0xD94:
                b.may_change |= self.v[off] != v
                self.v[off] = v
                return
            assert not (off == 0xD9C and v & 16), "the region's number is set another way"
            new = (v, is_) if off == 0xD9C else (base, v)
            assert not (new[1] & 1 and new[0] & (2 << (new[1] >> 1 & 31)) - 1), "a region starts at a multiple of its size"
            b.may_change |= b.regions.get(n) != new
            b.regions[n] = new
            return
        if size < 4:  # priorities are bytes
            low, mask = 8 * (off & 3), (1 << 8 * size) - 1
            off &= ~3
            v = self.v.get(off, 0) & ~(mask << low) | (v & mask) << low
        self.v[off] = v

    def enabled(self, n):
        return self.v.get(0x100 + n // 32 * 4, 0) >> n % 32 & 1


# ─── Loading a new board ─────────────────────────────────────────────────────


class St:
    """ST's own loader in the chip's ROM, on USART1, as AN3155 and AN2606
    (table 149) tell it.  It doesn't run on the emulated processor."""
    OWN = range(0x24020000, 0x24024000)

    def __init__(self, board):
        self.b, self.speed, self.at = board, False, self.question()
        next(self.at)

    def take(self, byte):
        if not self.speed:
            # It measures the speed by the first byte, whatever that is.
            assert byte == 0x7F, "puts ST's loader off"
            self.speed = True
            self.b.st_said += b"\x79"
        else:
            self.at.send(byte)

    def address(self):
        a = bytes([(yield), (yield), (yield), (yield)])
        good = (yield) == a[0] ^ a[1] ^ a[2] ^ a[3]
        a = int.from_bytes(a, "big")
        good = good and a % 4 == 0 and any(m >= MAIN and m <= a < m + n for m, n in self.b.blocks.items()) and a not in self.OWN
        self.b.st_said += b"\x79" if good else b"\x1f"
        return a if good else None

    def question(self):
        while True:
            op = yield
            if (yield) != op ^ 0xFF or op not in (2, 0x11, 0x21, 0x31):
                self.b.st_said += b"\x1f"
                continue
            self.b.st_said += b"\x79"
            if op == 2:
                self.b.st_said += b"\x01\x04\x85\x79"
                continue
            a = yield from self.address()
            if a is None:
                continue
            if op == 0x21:
                yield from self.go(a)
            n = yield
            if op == 0x11:
                assert (yield) == n ^ 0xFF
                self.b.st_said += b"\x79" + bytes(self.b.uc.mem_read(a, n + 1))
                continue
            d = bytearray()
            while len(d) <= n:
                d.append((yield))
            x = n
            for i in d:
                x ^= i
            assert (yield) == x and len(d) % 4 == 0
            self.b.uc.mem_write(a, bytes(d))
            self.b.st_said += b"\x79"

    def go(self, a):
        """It leaves its own clocks behind, to be on the safe side."""
        b = self.b
        b.rom, b.filling = None, True
        rcc = b.units[0x58024400].v
        rcc[0], rcc[0x10], rcc[0x54] = 1 | 1 << 24, 3, 3
        sp, b.pc = struct.unpack("<2I", b.uc.mem_read(a, 8))
        b.uc.reg_write(R.UC_ARM_REG_SP, sp)
        yield


class Line:
    """The PC's end of SERIAL USB, with what first_load.py uses of pyserial.
    `hook(line)` is called before each read, to do things to the board."""

    def __init__(self, board):
        self.b, self.parity, self.timeout, self.at, self.hook = board, "N", 1, 0, None

    def heard(self):
        return self.b.st_said if self.b.rom or self.b.st_said else self.b.said[self.at:]

    def take(self, n):
        d = self.heard()[:n]
        if self.b.rom or self.b.st_said:
            self.b.st_said = self.b.st_said[n:]
        else:
            self.at += len(d)
        return d

    def reset_input_buffer(self):
        self.b.st_said, self.at = b"", len(self.b.said)

    def write(self, d):
        if not self.b.rom:
            self.b.typed += d
            return
        for x in d:
            assert self.parity == "E", "ST's loader wants a parity bit"
            self.b.rom.take(x)

    def read(self, n):
        b = self.b
        if self.hook:
            self.hook(self)
        if b.pc is not None and len(self.heard()) < n:
            end = b.us + self.timeout * 1e6
            b.run(lambda: len(self.heard()) >= n or b.us > end, real_s=600)
        return self.take(n)


# ─── The board ───────────────────────────────────────────────────────────────

# Option bytes of a chip set up as docs/STM32H7.md says: closed, our loader
# first, its sectors write-protected and hidden.
# `MEMORY`: 192 KB of code memory and no check bits in main memory, which every
# board needs; `NEW`: as the chip comes.
MEMORY, NEW = {0x268: 2}, {0x268: 0x100}
CLOSED = {**MEMORY, 0x200: 0x51, 0x208: 0x6A << 24, 0x218: 0xC0, 0x230: 223 << 16}
TIM2, TAMP, USART1 = 51, 13, 82


class Board:
    """`image`: for all three memories.  Faults and switches are attributes;
    change them, then `restart`."""

    def __init__(self, image=None, number=1, options=None, **more):
        self.loader = images.loader((BUILD / "loader-h7").read_bytes())
        self.number, self.options = number, dict(MEMORY if options is None else {**MEMORY, **options})
        self.us, self.written = 0, set()
        self.no_hse, self.no_rng, self.case, self.ok = True, False, False, False
        self.rng_version, self.rng_forgets, self.bad_aes = 0x42, None, False
        self.switch = {i: i <= 4 for i in range(1, 9)}
        self.chip = SecureChip()
        self.typed, self.said, self.calendar, self.held = bytearray(), b"", None, ""
        self.w25, self.a, self.bb, self.aps = W25(self), M95(self, "A"), M95(self, "B"), Aps(self)
        self.w72 = None  # most boards need none: see `fit_w72`
        self.flash = bytearray(self.loader.ljust(0x10000, b"\xff"))
        self.quick = None  # see `on_transfer`; counts from the next start
        self.faults = collections.Counter()  # reads that went to the fault handler, and everything else that did
        self.backup, self.restarts, self.nxp, self.reds = {}, [], None, []
        self.boot, self.rom, self.st_said, self.filling = False, None, b"", False  # the BOOT button; ST's loader; fill-h7
        if image:
            for m in (self.w25, self.a, self.bb):
                m.mem[IMAGE_AT:IMAGE_AT + len(image)] = image
        for k, v in more.items():
            assert hasattr(self, k), k
            setattr(self, k, v)
        self.start("power")

    def close(self):
        if self.nxp:
            self.nxp.s.close()
        self.chip.close()
        if self.w72:
            self.w72.p.kill()
            self.w72.p.wait()

    def fit_w72(self):
        self.w72 = self.units[0x42005000].chip = W72(self)
        return self.w72

    def start(self, why):
        if why == "power":
            self.tca, self.screen = Tca(), Screen()
            self.aps.reset = False
            if self.nxp:
                self.nxp.s.close()
            self.nxp = Nxp(self.chip)
            if self.w72:
                self.w72.power = False
        uc = self.uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        uc.ctl_set_cpu_model(R.UC_CPU_ARM_CORTEX_M7)
        uc.mem_map(0x08000000, 0x10000)
        uc.mem_write(0x08000000, bytes(self.flash))
        uc.mem_map(0x08FFF000, 0x1000)
        uc.mem_write(0x08FFF800, struct.pack("<3I", self.number, 2, 3))
        uc.mem_map(TRAMPOLINE, 0x1000)
        # What the option word shares out.  The slow memory has no clock yet.
        word = self.options[0x268]
        code = {1: 64 << 10, 2: 128 << 10}.get(word & 3, 0)
        assert not word & 0x70
        self.blocks = {CODE: 0x10000 + code, SMALL: 0x10000, MAIN + code: (0x60000 if word >> 8 & 1 else 0x72000) - code}
        for base, size in self.blocks.items():
            uc.mem_map(base, size)
            # It holds anything at all, and not zeros.
            uc.mem_write(base, b"\xA5" * size)
        self.allowed = dict.fromkeys(self.blocks, UC_PROT_ALL)
        self.slow_on = self.may_change = False
        u = self.units = {base: Gpio(self, base) for base in GPIO}

        def add(base, c, *x):
            return u.setdefault(base, c(self, base, *x))

        self.xspi = {1: add(0x52005000, Xspi, self.aps), 2: add(0x5200A000, Xspi, self.w25)}
        add(0x58024400, Rcc).v[0x130] = {"power": 0xE00000, "itself": 0x1400000, "dog": 0x4400000}[why]
        add(0x58024800, Pwr), add(0x52002000, Flash)
        add(0x40003800, Spi, self.a), add(0x40003C00, Spi, self.bb)
        add(0x42005000, Spi, self.w72)
        add(0x40005400, I2c, {0x20: self.tca, 0x3C: self.screen}), add(0x40005800, I2c, {0x48: self.nxp})
        add(0x48020000, Rng), add(0x48021000, Saes), add(0x58004800, Dog)
        self.tim, self.sbs, self.tamp = add(0x40000000, Tim), add(0x58000400, Sbs), add(0x58004400, Tamp)
        self.tamp.v.update(self.backup)
        self.usart = add(0x42001000, Usart)
        add(0x58004000, Rtc)
        self.core = Core(self, 0xE000E000)
        self.dog_on, self.fed, self.same, self.times, self.other = False, self.us, None, 0, {}
        self.inside, self.asked, self.pending, self.regions, self.working, self.hide, self.in_firmware = [], False, set(), {}, False, False, False
        for base, size in ((0x40000000, 0x100000), (0x42000000, 0x100000), (0x48000000, 0x100000), (0x52000000, 0x100000),
                           (0x58000000, 0x100000), (0x5C000000, 0x100000), (0xE0000000, 0x1000), (0xE0001000, 0x1000),
                           (0xE000E000, 0x1000), (0xE0040000, 0x1000)):
            uc.mmio_map(base, size, self.on_read, base, self.on_write, base)
        uc.hook_add(UC_HOOK_MEM_WRITE, self.on_flash, begin=0x08000000, end=0x0800FFFF)
        self.fault = self.error = self.at_fault = None
        uc.hook_add(UC_HOOK_MEM_UNMAPPED | UC_HOOK_MEM_PROT, self.on_nothing)
        uc.reg_write(R.UC_ARM_REG_C1_C0_2, 0xF << 20)
        uc.reg_write(R.UC_ARM_REG_FPEXC, 0x40000000)
        sp, self.pc = struct.unpack_from("<2I", self.flash)
        uc.reg_write(R.UC_ARM_REG_SP, sp)
        self.look, self.red = 0, None
        self.rom, self.st_said, self.filling = None, b"", False
        if self.boot:
            self.rom, self.pc = St(self), None
        elif sp == 0xFFFFFFFF:
            self.pc = None  # nothing to start

    def tick(self, us):
        self.us += us
        if self.dog_on and self.us - self.fed > 16_500_000:
            raise Restart("dog")

    # Processor to units.  An exception inside a hook would be lost, so it
    # is kept for `around`.  These two run millions of times.

    def stop(self, error=None):
        self.asked = True
        self.error = self.error or error
        self.uc.emu_stop()

    def on_read(self, uc, off, size, base):
        at = base + off
        try:
            self.us += 1
            if self.same == at:
                # The same question over and over: let time pass.  The loader
                # has no clock, it only counts.
                self.times += 1
                if self.times > 50 and self.in_firmware and not getattr(self.units.get(at & ~0x3FF), "COUNTED", False):
                    self.tick(100)
            else:
                self.same, self.times = at, 0
            if base == 0xE000E000:
                v = self.core.read(off & ~3, size) >> 8 * (off & 3)
            elif at == 0xE0001004:
                v = self.us * MHZ
            else:
                u, low = self.units.get(at & ~0x3FF), at & 0x3FF
                v = u.read(low, size) if u else self.other.get(at, 0)
                # Time for `run` to look around.  Going on after a stop does
                # the same read again, so never where a read takes something.
                if self.us > self.look and low not in (u.TAKES if u else ()):
                    self.look = self.us + 1000
                    self.stop()
            return v & (1 << 8 * size) - 1
        except (Exception, Restart) as e:  # noqa: BLE001
            self.stop(e)
            return 0

    def on_write(self, uc, off, size, v, base):
        at = base + off
        try:
            self.us += 1
            self.same = None
            if base == 0xE000E000:
                self.core.write(off, size, v)
                if self.may_change:
                    self.stop()
                if self.pending:
                    # At the next read: a write that stops is done twice.
                    self.look = 0
                return
            u = self.units.get(at & ~0x3FF)
            if u:
                u.write(at & 0x3FF, size, v & (1 << 8 * size) - 1)
            else:
                self.other[at] = v
            if self.working or self.hide or self.slow_on and SLOW not in self.blocks:
                self.stop()
        except (Exception, Restart) as e:  # noqa: BLE001
            self.stop(e)

    def on_flash(self, uc, _, at, size, v, *__):
        try:
            assert self.units[0x52002000].v[0x10] & 3 == 2, "writes to flash with the lock closed"
            assert (at < 0x0800C000) == self.filling, "writes over the loader"
            assert bytes(uc.mem_read(at, size)) == b"\xff" * size, "writes flash twice"
        except AssertionError as e:
            self.stop(e)

    def on_transfer(self, uc, at, size, _):
        """`quick`: where the firmware's `transfer(self, buf)` for the backup
        chips runs, and its first bytes, since other pieces run there too.
        Does the whole of it at once, for tests that move megabytes; the
        others go through the port's registers."""
        try:
            if uc.mem_read(at, len(self.quick[1])) != self.quick[1]:
                return
            result, _, buf, n = (uc.reg_read(r) for r in (R.UC_ARM_REG_R0, R.UC_ARM_REG_R1, R.UC_ARM_REG_R2, R.UC_ARM_REG_R3))
            chip = next((c for c in (self.a, self.bb) if c.selected), None)
            if chip:
                uc.mem_write(buf, bytes(map(chip.byte, uc.mem_read(buf, n))))
            self.us += 2 * n
            uc.mem_write(result, b"\xff")  # Ok(())
            uc.reg_write(R.UC_ARM_REG_PC, uc.reg_read(R.UC_ARM_REG_LR))
        except Exception as e:  # noqa: BLE001
            self.stop(e)

    def on_nothing(self, uc, kind, at, size, v, _):
        self.fault = f"may not touch {at:08X}"
        self.at_fault = kind, at
        return False

    def on_isr(self, uc, *_):
        uc.reg_write(R.UC_ARM_REG_R0, 16 + self.inside[-1][2])

    # Wires

    def drive(self, port, pin):
        return next(u for b, u in self.units.items() if GPIO.get(b) == port).drive(pin)

    def wires(self):
        for chip, port, pin in ((self.a, "B", 12), (self.bb, "A", 15)):
            on = self.drive(port, pin) == 0
            if on != chip.selected:
                if on:
                    self.wired(*Spi.WIRES[0x40003800 if chip is self.a else 0x40003C00])
                chip.select(on)
        if self.w72:
            self.w72.wires(self.drive)
        red = self.drive("B", 5) == 1
        if red != self.red:
            self.reds.append(red)
            self.red = red

    def handed(self, port, pin):
        """Whether a unit drives this pin."""
        return next(u for b, u in self.units.items() if GPIO.get(b) == port).function(pin) is not None

    def wired(self, function, *pins):
        for p in pins:
            u = next(u for b, u in self.units.items() if GPIO.get(b) == p[0])
            assert u.function(int(p[1:])) == function, f"P{p} isn't handed over"

    KEY_WIRES = {("A", 1): "R0", ("A", 2): "R1", ("A", 3): "R2", ("B", 0): "R3", ("C", 0): "C0", ("C", 1): "C1", ("A", 0): "C2"}
    KEYS = "0ABC\r123Dv456E^789F<"

    def key_wires(self, name):
        """Low if driven low, or through the diodes of switch 5 or a key."""
        pins = {v: self.drive(*k) for k, v in self.KEY_WIRES.items()}
        joined = [("C2", "R3")] if self.switch[5] else []
        for k in self.held.replace(" ", ""):
            r, n = divmod(self.KEYS.index(k), 5)
            ends = (f"R{r}", f"C{n // 2}")
            joined.append(ends[::-1] if n % 2 else ends)
        return 0 if pins[name] == 0 or any(a == name and pins[b] == 0 for a, b in joined) else 1

    def press(self, text):
        """Type on the keys, as quickly as a person might."""
        # It wants to see them all up first.
        for self.held in " ".join(f" {text} ").replace("  ", " "):
            end = self.us + 60_000
            self.run(lambda: self.us > end)

    def say(self, command, *ends, **k):
        """On the serial port: what comes until one of `ends`."""
        at, ends = len(self.said), ends or ("\r\nOK\r\n",)
        self.typed += command.encode() + b"\r"
        self.run(lambda: any(e.encode() in self.said[at:] for e in ends), **k)
        return self.said[at:].decode().replace("\r\n", "\n")

    def level(self, port, pin):
        d, at = self.drive(port, pin), (port, pin)
        if at in self.KEY_WIRES:
            return self.key_wires(self.KEY_WIRES[at])
        ground = {("B", 8): self.switch[6], ("B", 4): self.switch[7], ("B", 9): self.switch[8], ("C", 13): self.case, ("B", 1): self.ok}
        if at in ground:
            if at == ("B", 4):
                u = next(u for b, u in self.units.items() if GPIO.get(b) == "B")
                # The board has no resistor there, as it has for the others.
                assert u.v.get(0, 0xFFFFFFFF) >> 8 & 3 or u.v.get(0xC, 0) >> 8 & 3 == 1, "switch 7 needs the chip's pull-up"
            return int(not ground[at])
        if at == ("A", 8) and self.w72:
            return self.w72.ready()
        return 1 if d is None else d

    def blinks(self):
        """How often it blinks red between two pauses, once it does."""
        groups = []
        for x in self.reds:
            if x is None:
                groups.append(0)
            elif x and groups:
                groups[-1] += 1
        return groups[-2] if len(groups) > 3 and groups[-2] and groups[-2] == groups[-3] else 0

    def stack_used(self):
        """The most the firmware has used of its stack since it started."""
        stack = bytes(self.uc.mem_read(STACK_AT, STACK))
        return len(stack.lstrip(PAINT))

    def light(self):
        return {0: "green", 1: "red", None: "off"}[self.drive("B", 5)]

    # Running

    def priority(self, n):
        return self.core.v.get(0x400 + n // 4 * 4, 0) >> 8 * (n % 4) & 0xF0

    def interrupts(self):
        """Start the most urgent one that may, or go back from one."""
        uc = self.uc
        if self.inside and uc.reg_read(R.UC_ARM_REG_PC) == TRAMPOLINE:
            _, saved, _ = self.inside.pop()
            if saved is None:
                self.after_fault()
            else:
                uc.context_restore(saved)
        if uc.reg_read(R.UC_ARM_REG_PRIMASK) & 1 or uc.reg_read(R.UC_ARM_REG_FAULTMASK) & 1:
            return
        waiting = [(self.priority(n), n) for n in self.pending if self.core.enabled(n)]
        if not waiting or self.inside and min(waiting)[0] >= self.inside[-1][0]:
            return
        level, n = min(waiting)
        self.pending.discard(n)
        self.inside.append((level, uc.context_save(), n))
        # As a call between two instructions, below all that is on the stack.
        uc.reg_write(R.UC_ARM_REG_SP, uc.reg_read(R.UC_ARM_REG_SP) - 128 & ~7)
        self.jump(16 + n)

    def jump(self, n):
        """To the handler of exception `n`."""
        table = self.core.v.get(0xD08, 0x08000000)
        # A handler doesn't start in the middle of an "if-then" block.
        self.uc.reg_write(R.UC_ARM_REG_XPSR, self.uc.reg_read(R.UC_ARM_REG_XPSR) & ~0x0600FC00)
        self.uc.reg_write(R.UC_ARM_REG_LR, TRAMPOLINE | 1)
        self.uc.reg_write(R.UC_ARM_REG_PC, struct.unpack("<I", self.uc.mem_read(table + 4 * n, 4))[0])

    SAVED = [R.UC_ARM_REG_R0, R.UC_ARM_REG_R1, R.UC_ARM_REG_R2, R.UC_ARM_REG_R3, R.UC_ARM_REG_R12, R.UC_ARM_REG_LR,
             R.UC_ARM_REG_PC, R.UC_ARM_REG_XPSR, *range(R.UC_ARM_REG_S0, R.UC_ARM_REG_S0 + 16), R.UC_ARM_REG_FPSCR]

    def to_fault(self):
        """The memory protection has stopped something: to the fault handler,
        with the long frame, which has the floating point registers too."""
        uc, (kind, at) = self.uc, self.at_fault
        reads, runs = kind == UC_MEM_READ_PROT, kind == UC_MEM_FETCH_PROT
        self.faults["window" if reads and WINDOW <= at < WINDOW + (1 << 20) else self.fault] += 1
        if self.inside and self.inside[-1][0] < 0:
            raise AssertionError(f"locks up: {self.fault} in the fault handler")
        self.fault = self.at_fault = None
        v = self.core.v
        v[0xD28] = v.get(0xD28, 0) | (1 if runs else 0x82)
        v[0xD2C] = v.get(0xD2C, 0) | 1 << 30
        if not runs:
            v[0xD34] = at
        regs = uc.reg_read_batch(self.SAVED)
        sp = uc.reg_read(R.UC_ARM_REG_SP)
        frame = sp - 104 & ~7
        regs = [*regs[:7], regs[7] & ~0x3FF | (frame + 104 != sp) << 9, *regs[8:]]
        uc.mem_write(frame, struct.pack("<26I", *regs, 0))
        uc.reg_write(R.UC_ARM_REG_SP, frame)
        self.inside.append((-1, None, None))
        self.jump(3)

    def after_fault(self):
        uc = self.uc
        frame = uc.reg_read(R.UC_ARM_REG_SP)
        regs = list(struct.unpack("<25I", uc.mem_read(frame, 100)))
        skipped, regs[7] = regs[7] >> 9 & 1, regs[7] & ~0x3FF | 1 << 24
        uc.reg_write(R.UC_ARM_REG_SP, frame + 104 + 4 * skipped)
        uc.reg_write_batch(list(zip(self.SAVED, [*regs[:6], regs[6] | 1, *regs[7:]])))

    def may(self, at):
        """What the memory protection lets the processor do there."""
        if not self.core.v[0xD94] & 1:
            return UC_PROT_ALL
        for n in range(15, -1, -1):
            base, is_ = self.regions.get(n, (0, 0))
            size = 2 << (is_ >> 1 & 31)
            off = at - (base & ~31)
            if is_ & 1 and 0 <= off < size and (size < 256 or not is_ >> 8 + off // (size // 8) & 1):
                do = {0: 0, 3: UC_PROT_READ | UC_PROT_WRITE, 6: UC_PROT_READ}[is_ >> 24 & 7]
                return do | (UC_PROT_EXEC if do and not is_ >> 28 & 1 else 0)
        # The processor's own map: nothing runs from the units and above.
        return UC_PROT_ALL

    def protect(self):
        self.may_change = False
        for base, size in self.blocks.items():
            # Past the first KB, which has its own rule (`guarded`).
            now = self.may(base + 0x800)
            assert now == self.may(base + size - 1), "a rule for half a memory"
            if now != self.allowed[base]:
                self.uc.mem_protect(base, size, now)
                self.allowed[base] = now

    def guarded(self):
        """Nobody gets anything from address zero."""
        return self.may(CODE) == 0

    def add(self, base, size):
        self.uc.mem_map(base, size)
        self.blocks[base], self.allowed[base] = size, UC_PROT_ALL
        self.protect()

    def around(self):
        if self.error:
            raise self.error
        if self.working:
            self.working = False
            if WINDOW not in self.blocks:
                # Only the first megabyte: the rest is shut.
                self.add(WINDOW, 1 << 20)
        if self.slow_on and SLOW not in self.blocks:
            self.add(SLOW, 0x8000)
        if self.may_change:
            self.protect()
        if self.hide:
            self.hide = False
            self.flash[:] = self.uc.mem_read(0x08000000, 0x10000)
            if self.options.get(0x230):
                self.uc.mem_protect(0x08000000, 7 * 0x2000, 0)
            self.in_firmware = True
            self.uc.mem_write(STACK_AT, PAINT * (self.uc.reg_read(R.UC_ARM_REG_SP) - 64 - STACK_AT))
            core = bytes(self.uc.mem_read(CODE, 128 << 10))
            isr = struct.unpack_from("<I", core, 0x400 + 4 * 16)[0] & ~1
            self.uc.hook_add(UC_HOOK_CODE, self.on_isr, begin=(at := core.index(b"\xef\xf3\x05\x80", isr) + 4), end=at)
            if self.quick:
                self.uc.hook_add(UC_HOOK_CODE, self.on_transfer, begin=self.quick[0], end=self.quick[0])
            _, shut = self.regions[0]
            assert shut >> 24 & 7 == 0 and shut & 1, "the other outside memory is shut"
            assert self.allowed[WINDOW] == UC_PROT_READ, "nothing changes the image any more, and nothing runs there"

    def run(self, until, limit_s=120, real_s=600):
        """Until `until()` is true: within so many of the board's own seconds.
        `real_s`, ours, only ends a run that hangs: a busy computer is slow."""
        end, stop = self.us + int(limit_s * 1e6), time.monotonic() + real_s
        while not until():
            assert self.us < end, f"took too long, at {self.pc:08X}"
            assert time.monotonic() < stop, f"stuck near {self.pc:08X}"
            uc = self.uc
            try:
                # Stops come only from the hooks: a timed stop can cut a load
                # of two words in half, and going on then repeats it wrongly.
                self.asked = False
                try:
                    uc.emu_start(self.pc | 1, TRAMPOLINE, timeout=90_000_000)
                except UcError as e:
                    if self.at_fault and e.errno in (UC_ERR_READ_PROT, UC_ERR_WRITE_PROT, UC_ERR_FETCH_PROT) and not self.error:
                        self.to_fault()
                        self.pc = uc.reg_read(R.UC_ARM_REG_PC)
                        continue
                    # "Wait for event", which Unicorn doesn't know; it has
                    # passed it by.
                    pc = uc.reg_read(R.UC_ARM_REG_PC)
                    if self.fault or self.error or bytes(uc.mem_read(pc - 2, 2)) != b"\x20\xbf":
                        raise
                self.around()
                if not self.asked and uc.reg_read(R.UC_ARM_REG_PC) != TRAMPOLINE:
                    self.tick(200)  # it waits for an interrupt
                if self.tim.look():
                    self.pending.add(TIM2)
                if self.usart.look():
                    self.pending.add(USART1)
                if self.tamp.v.get(0x2C, 0) & 1 and self.case:
                    self.pending.add(TAMP)
                self.interrupts()
                self.pc = uc.reg_read(R.UC_ARM_REG_PC)
            except Restart as e:
                self.restart(str(e))
            except UcError as e:
                raise AssertionError(f"stops at {uc.reg_read(R.UC_ARM_REG_PC):08X}: {e}, {self.fault}") from (self.error or e)
        return self

    def restart(self, why="power"):
        if not self.in_firmware:
            self.flash[:] = self.uc.mem_read(0x08000000, 0x10000)
        else:  # the rest may be hidden, and was taken then
            self.flash[0xE000:] = self.uc.mem_read(0x0800E000, 0x2000)
        self.backup = dict(self.tamp.v)
        self.restarts.append(why)
        self.start(why)
