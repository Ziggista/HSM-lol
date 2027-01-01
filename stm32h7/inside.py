#!/usr/bin/env python3
"""Cut the finished firmware into pieces that run inside the chip.

    inside.py cut ELF OUT.elf [--emulator] [--report]

`image.py make` calls `cut` by itself.  What the pieces are for, and what
happens with them in the chip, is in inside/src/lib.rs.

The linker has put the program together for the memory outside, and has left
its notes: which input section went where (the map file), each place that holds
an address (--emit-relocs), and a copy of what it was given (--reproduce),
which tells the end of one constant from the start of the next.  With those,
every function and constant can be moved on its own, as the linker does it:

- the core, at the start of the code memory: the part that loads the others,
  its tables, what interrupts need at once, and what is used all the time;
- pieces of up to 4 KB with the other functions, each with its place in the
  work area.  Only a call into another piece, or an address of a function
  that is passed around, goes through an entry in the core.  So does a call
  from a piece to a function in the core that calls pieces itself, because
  the caller's piece may be gone when it returns;
- constants, on pages with a hash each.

Which functions share a piece, and which pieces share a place, decides only
the speed.  It comes from inside-profile.txt, which inside_profile.py
makes from recordings of an emulated board, and for functions that aren't in there from who calls whom.

The cut checks itself: first it does every place that holds an address again
for the linker's own addresses, and that must give the linker's own bytes.
"""
import argparse
import bisect
import collections
import hashlib
import json
import pathlib
import re
import struct
import sys
import tarfile

HERE = pathlib.Path(__file__).resolve().parent
PROFILE = HERE / "inside-profile.txt"

# As in inside/src.
SIZE, UNIT, PAGE, MAX_PIECES = 192 << 10, 256, 1024, 767
PAGES = 8 * PAGE      # at the end, for constants (inside/src/serve.rs)
IN_CORE = MAX_PIECES  # instead of a piece's number
HEADER = 1024       # of the image; the core's first KB, which stays shut
PIECE = 4096        # the most, unless one function is larger
HASHED = 32

ABS32, CALL, JUMP24, MOVW, MOVT, PREL31, JUMP19 = 2, 10, 30, 47, 48, 42, 51


class Chip:
    """Where things go on the board."""
    BASE = 0x00000000
    WINDOW = 0x90000000
    CORE = 128 << 10        # the most the core may take; the rest is work area
    # Variables are moved here, largest first, where they fit.
    ROOM = [(0x24040000, 0x32000), (0x20000000, 0x10000), (0x30000000, 0x8000)]


class Emulator:
    """QEMU's mps2-an500: plain memory in place of the code memory."""
    BASE = 0x00100000
    WINDOW = 0x60000000
    CORE = Chip.CORE
    ROOM = None             # variables stay where the linker put them


# In the core whatever the profile says, with all that they call: what brings
# the pieces in, and what has to work when that doesn't.
ALWAYS = re.compile(r"9inside_h7|^inside_|^__aeabi_mem|^mem(cpy|move|set|cmp)$|compiler_builtins3mem|NonMaskableInt")
# Where a handler goes only when it gives up, or writes to the log.
GIVES_UP = re.compile(r"panic|_fail|9sys_reset|defmt|4core3fmt|4core3str")
# What the interrupts of USB and the clock run by way of pointers.  The
# emulated board has neither.
URGENT = re.compile(r"on_interrupt|time_driver|TIM2|OTG_HS|LPUART1|USART1|21embassy_time_queue|14embassy_executor3raw")
# What each byte to a chip on the board goes through: in pieces, these and
# the code that wants the bytes would keep replacing each other.
BUSES = re.compile(r"6hsm_h75board.*(3Bus|SpiPort|10read_image)|13embassy_stm32(3i2c|3spi|4gpio)|5hw_h7(4xspi|5flash|4saes)|"
                   r"12embassy_time|11secure_chip5se05x2t1|7storage6mirror")
# Reads its table for every byte that is checked, here and on the emulated board.
SUMS = re.compile(r"7storage5crc32")
# And each letter on the screen, and the look at the keys while it waits for
# one; the constants are the font.
SCREEN = re.compile(r"4port6screen|17embedded_graphics|12CharSearcher|3str4iterNtB2_5Chars|15encode_utf8_raw|rectangle6points|"
                    r"5panel5Panel(4keys|5armed)|4port5panel(4keys|5armed)|7pin_pad4Desk(4keys|5pause)")
# Tiny ones that everything calls, whatever piece they would be in.
HELPERS = re.compile(r"SliceIndex|6subtle|8split_at|13crypto_bigint10primitives|UintRef|7ctutils6choice")
# The drivers read these for every byte on a bus.  The emulated board has none.
# The last two are the self-tests' tables.
DRIVERS = re.compile(r"13embassy_stm32.*4info4INFO|^_RNv\w*6hsm_h75board|^mlk_zetas$|^<internal>:\(\.rodata\.cst8\)")
# Signed or checked by itself, and written after the hashes are made.
RAW = re.compile(r"selftest15IMAGE_SIGNATURE")


def u32(b, at):
    return struct.unpack_from("<I", b, at)[0]


class Atom:
    """One input section: it moves as a whole."""
    __slots__ = ("at", "data", "size", "align", "section", "title", "names", "relocs", "kind", "to", "piece", "index")

    def __init__(self, at, size, align, section, title):
        self.at, self.size, self.align, self.section, self.title = at, size, max(align, 1), section, title
        self.names, self.relocs, self.kind, self.to, self.piece, self.data = [], [], None, None, None, None

    def name(self):
        return self.names[0] if self.names else self.title


class Elf:
    def __init__(self, path):
        self.raw = b = path if isinstance(path, bytes) else pathlib.Path(path).read_bytes()
        shoff, = struct.unpack_from("<I", b, 32)
        size, n, names = struct.unpack_from("<3H", b, 46)
        heads = [struct.unpack_from("<10I", b, shoff + i * size) for i in range(n)]
        text = lambda at: b[at:b.index(b"\0", at)].decode()  # noqa: E731
        self.sections = [(text(heads[names][4] + h[0]), *h[1:]) for h in heads]
        sym = next(s for s in self.sections if s[1] == 2)
        strings = self.sections[sym[6]]
        self.symbols = []
        for i in range(sym[5] // 16):
            name, value, size, info, _, where = struct.unpack_from("<IIIBBH", b, sym[4] + 16 * i)
            self.symbols.append((text(strings[4] + name) if name else "", value, size, info & 15, where))
        self.relocs, self.by_target = [], {}
        for s in self.sections:
            if s[1] == 9:  # SHT_REL
                target = self.sections[s[7]][0]
                for i in range(s[5] // 8):
                    at, info = struct.unpack_from("<2I", b, s[4] + 8 * i)
                    self.relocs.append((target, at, info & 0xFF, self.symbols[info >> 8]))
                    self.by_target.setdefault(s[7], []).append((at, info & 0xFF, self.symbols[info >> 8]))

    def section(self, name):
        return next((s for s in self.sections if s[0] == name), None)

    def bytes(self, name):
        s = self.section(name)
        return self.raw[s[4]:s[4] + s[5]] if s[1] != 8 else b""


class Inputs:
    """The object files that the linker was given."""

    def __init__(self, path):
        self.files, self.known = {}, {}
        with tarfile.open(path) as t:
            for m in t:
                if m.isfile() and m.name.endswith((".o", ".rlib", ".a")):
                    self.files[m.name.split("/", 1)[1]] = t.extractfile(m).read()

    def member(self, path):
        """`path`, or `archive(member)`, as the map says it."""
        m = re.fullmatch(r"(.*)\((.*)\)", path)
        if not m:
            return self.files[path.lstrip("/")]
        b, at, long = self.files[m[1].lstrip("/")], 8, b""
        while at < len(b):
            name, size = b[at:at + 16].rstrip(), int(b[at + 48:at + 58])
            data = b[at + 60:at + 60 + size]
            if name == b"//":
                long = data
            elif name[:1] == b"/" and name[1:].isdigit():
                name = long[int(name[1:]):].split(b"\n")[0]
            if name.rstrip(b"/").decode() == m[2]:
                return data
            at += 60 + size + size % 2
        raise KeyError(path)

    def places(self, title):
        """For an input section, `path:(name)`: offset to (section, addend)
        for each place that refers to a section there."""
        if title not in self.known:
            path, name = re.fullmatch(r"(.*):\((.*)\)", title).groups()
            e = self.known.get(path) or self.known.setdefault(path, Elf(self.member(path)))
            (i,) = [i for i, x in enumerate(e.sections) if x[0] == name] or [None]
            out = self.known[title] = {}
            for off, kind, (_, value, _, skind, where) in e.by_target.get(i, []):
                if kind == ABS32 and 0 < where < 0xFF00:
                    add = u32(e.raw, e.sections[i][4] + off)
                    out[off] = f"{path}:({e.sections[where][0]})", add + value & 0xFFFFFFFF
        return self.known[title]


def read_map(path):
    """Atoms, and symbols with their addresses."""
    atoms, named, section = [], [], None
    for line in open(path, errors="replace"):
        m = re.match(r" *([0-9a-f]+) +([0-9a-f]+) +([0-9a-f]+) +(\d+)( +)(.*)", line)
        if not m:
            continue
        at, size, align, depth, title = int(m[1], 16), int(m[3], 16), int(m[4]), len(m[5]), m[6]
        if depth == 1:
            section = title
        elif depth == 9 and size and not re.match(r"\S+ = |\. = ", title):
            atoms.append(Atom(at, size, align, section, title))
        elif depth == 9 and not size and title.startswith("<internal>"):
            continue
    return atoms


def find_map(elf):
    """The one that the linker wrote for this very file, whatever else has
    been built since."""
    elf = pathlib.Path(elf)
    for p in [elf.with_suffix(".map"), *sorted(elf.parent.glob("build/**/out/inside.map"), key=lambda p: -p.stat().st_mtime)]:
        if p.exists():
            yield p


def t32(a, b):
    return struct.pack("<2H", a, b)


def read_field(kind, data, off, at):
    """The address that a place holds."""
    if kind == ABS32:
        return u32(data, off)
    a, b = struct.unpack_from("<2H", data, off)
    if kind in (CALL, JUMP24):
        s, j1, j2 = a >> 10 & 1, b >> 13 & 1, b >> 11 & 1
        v = s << 24 | (1 ^ j1 ^ s) << 23 | (1 ^ j2 ^ s) << 22 | (a & 0x3FF) << 12 | (b & 0x7FF) << 1
        return (at + 4 + v - (s << 25)) & 0xFFFFFFFF
    if kind in (MOVW, MOVT):
        return (a & 15) << 12 | (a >> 10 & 1) << 11 | (b >> 12 & 7) << 8 | b & 0xFF
    raise SystemExit(f"inside.py: doesn't know relocation {kind}")


def write_field(kind, data, off, at, to):
    if kind == ABS32:
        struct.pack_into("<I", data, off, to)
        return
    a, b = struct.unpack_from("<2H", data, off)
    if kind in (CALL, JUMP24):
        v = (to & ~1) - (at + 4)
        assert -1 << 24 <= v < 1 << 24, "too far for a call"
        s, i1, i2 = v >> 24 & 1, v >> 23 & 1, v >> 22 & 1
        a = a & 0xF800 | s << 10 | v >> 12 & 0x3FF
        b = b & 0xD000 | (1 ^ i1 ^ s) << 13 | (1 ^ i2 ^ s) << 11 | v >> 1 & 0x7FF
    else:
        v = to >> 16 if kind == MOVT else to & 0xFFFF
        a = a & 0xFBF0 | v >> 12 | (v >> 11 & 1) << 10
        b = b & 0x8F00 | (v >> 8 & 7) << 12 | v & 0xFF
    struct.pack_into("<2H", data, off, a, b)


class Program:
    """The linked file, as atoms that know what they refer to."""

    def __init__(self, path):
        self.elf = e = Elf(path)
        for p in find_map(path):
            self.atoms = read_map(p)
            if self.fits():
                self.inputs = Inputs(p.with_name("inside.tar"))
                break
        else:
            raise SystemExit(f"inside.py: no linker map fits {path}; build it again")
        self.read()

    def fits(self):
        """Is this map of this file?"""
        e, atoms = self.elf, self.atoms
        ends = {}
        for a in atoms:
            ends[a.section] = max(ends.get(a.section, 0), a.at + a.size)
        for name in (".text", ".rodata", ".data", ".bss"):
            s = e.section(name)
            if name not in ends or not ends[name] <= s[3] + s[5] < ends[name] + 64:
                return False
        starts = {a.at for a in atoms if a.section == ".text"}
        functions = [s for s in e.symbols if s[3] == 2 and s[2]]
        inner = sum((s[1] & ~1) not in starts for s in functions)
        return inner < len(functions) // 50

    def read(self):
        e = self.elf
        atoms = self.atoms = [a for a in self.atoms if a.section in (".vector_table", ".text", ".rodata", ".data", ".bss", ".uninit")]
        # Some of the map's lines are parts of the vector table.
        atoms.sort(key=lambda a: a.at)
        for x, y in zip(atoms, atoms[1:]):
            assert x.at + x.size <= y.at, f"two things in one place: {x.title}, {y.title}"
        self.starts = [a.at for a in atoms]
        for i, a in enumerate(atoms):
            a.index = i
            s = e.section(a.section)
            a.data = bytearray(e.raw[s[4] + a.at - s[3]:][:a.size]) if s[1] != 8 else None
            a.kind = {".text": "code", ".rodata": "const", ".vector_table": "vectors"}.get(a.section, "var")
            # Written to be run from RAM: here all code is.
            if a.section == ".data" and ".data.ramfunc" in a.title:
                a.kind = "code"
        self.fixed = {}
        for name, value, size, kind, where in e.symbols:
            if kind == 3 or not name or name.startswith("$"):
                continue
            a = self.find(value & ~1 if kind == 2 else value)
            if a and (kind != 0 or a.kind == "code"):
                a.names.append(name)
                self.fixed.setdefault(name, (a, value - a.at))
        titles = collections.defaultdict(list)
        for a in atoms:
            titles[a.title].append(a)
        for section, at, kind, (name, value, size, skind, where) in e.relocs:
            a = self.find(at)
            if a is None or section in (".defmt",):
                continue
            off = at - a.at
            to = read_field(kind, a.data, off, at)
            if kind in (MOVW, MOVT):
                to = value              # the linker's sum is checked below
            elif kind in (CALL, JUMP24):
                # It may go by way of a thunk, for a target far away.
                if to != value & ~1:
                    thunk = self.find(to)
                    assert thunk and "thunk" in thunk.title, f"a call into the middle of {name}"
                to = value
            goal = None
            if skind == 0 or where >= 0xFF00:
                # A name from the linker script, or a plain number.
                goal = (name, (to - value) & 0xFFFFFFFF)
            elif e.sections[where][0] not in (".vector_table", ".text", ".rodata", ".data", ".bss", ".uninit"):
                goal = (None, to)      # the log's message numbers
            elif skind == 3:
                # All that the linker says is the section.  The object file
                # knows which part of it; for the linker's own, like merged
                # strings, which are moved together, the address will do.
                t = self.find(to)
                if not a.title.startswith("<internal>"):
                    title, add = self.inputs.places(a.title)[off]
                    found = titles.get(title, [])
                    if found:
                        (t,) = found
                        assert t.at + add & 0xFFFFFFFF == to, f"{a.name()} and its object file disagree"
                assert t, f"{a.name()} points nowhere"
                goal = (t, to - t.at)
            else:
                t = self.find(value & ~1 if skind == 2 else value)
                assert t, f"{a.name()} points at {name}, which isn't there"
                goal = (t, to - t.at)
            a.relocs.append((off, kind, goal))
        # Do it all again for where it is.  Calls by way of a thunk go straight
        # in the cut, so here they differ.
        for a in atoms:
            if a.data is None:
                continue
            again = bytearray(a.data)
            for off, kind, (t, add) in a.relocs:
                if kind in (CALL, JUMP24) and read_field(kind, a.data, off, a.at + off) != t.at + add & ~1:
                    continue
                write_field(kind, again, off, a.at + off, self.old(t, add))
            assert again == a.data, f"{a.name()}: doesn't come out as the linker made it"

    def old(self, t, add):
        if isinstance(t, Atom):
            return t.at + add
        if t is None:
            return add
        return next(s[1] for s in self.elf.symbols if s[0] == t) + add & 0xFFFFFFFF

    def jumps(self, a):
        """May `a` call an address in a register?  Any halfwords that look
        like it count, also in its constants: too many cost only an entry."""
        half = struct.unpack_from(f"<{len(a.data) // 2}H", a.data)
        return any(h & 0xFF80 == 0x4780 or h & 0xFF87 == 0x4700 and h != 0x4770       # blx, bx
                   or h & 0xFF7F == 0xF85F and k >> 12 == 15                          # ldr pc, a constant
                   or h & 0xFFF0 in (0xF8D0, 0xF850) and h & 15 != 13 and k >> 12 == 15
                   for h, k in zip(half, (*half[1:], 0)))

    def find(self, at):
        i = bisect.bisect_right(self.starts, at) - 1
        if i < 0:
            return None
        a = self.atoms[i]
        return a if at < a.at + a.size else None


def tag(name):
    """A function's name in the profile, without what changes in it from one
    version, or place on the disk, to the next."""
    name = re.sub(r"17h[0-9a-f]{16}E", "", re.sub(r"Cs[0-9A-Za-z]+_", "", name))
    return hashlib.sha256(name.encode()).hexdigest()[:10]


def const_tag(a):
    """The same for a constant, by what is in it: most have no name."""
    data, to = bytearray(a.data), []
    for off, kind, (t, add) in a.relocs:
        data[off:off + 4] = bytes(4)
        to.append((off, tag(t.name()) if isinstance(t, Atom) and t.kind == "code" else ""))
    return hashlib.sha256(repr((bytes(data), sorted(to))).encode()).hexdigest()[:10]


def read_profile(path):
    """(names in the core, constants there, [(unit, names of a piece)])"""
    lines = [json.loads(x) for x in pathlib.Path(path).read_text().splitlines()] if pathlib.Path(path).exists() else []
    own = {x[0]: x[1:] for x in lines if isinstance(x[0], str)}
    return own.get("core", []), own.get("constants", []), [(x[0], x[1:]) for x in lines if isinstance(x[0], int)]


class Cut:
    def __init__(self, program, place, profile=PROFILE):
        self.p, self.c = program, place
        self.code = [a for a in program.atoms if a.kind == "code" and "thunk" not in a.title]
        self.hot, self.read_often, self.together = read_profile(profile)
        odd = [a.name() for a in self.code if re.search(r"OUTLINED_FUNCTION|\.cold\b", a.name())]
        if odd:
            raise SystemExit(f"inside.py: {odd[0]} isn't a function that others call: build without outlining (.cargo/config.toml)")
        self.choose_core()
        self.make_pieces()
        self.make_entries()
        self.place()
        self.write()

    # What goes where

    def callees(self, a):
        return [t for _, _, (t, _) in a.relocs if isinstance(t, Atom)]

    def choose_core(self):
        """The part that loads the rest must not need it."""
        by = {}
        for a in self.code:
            for n in a.names:
                by[n] = a
        self.by = by
        core, todo = set(), [a for a in self.code if ALWAYS.search(a.name()) or any(ALWAYS.search(n) for n in a.names)]
        while todo:
            a = todo.pop()
            if a in core:
                continue
            core.add(a)
            todo += [t for t in self.callees(a) if t.kind == "code"]
        # All that an interrupt's handler calls.  If that had to be fetched, a
        # frequent one would throw out what it interrupts each time, and that
        # would never get on.
        todo = [t for a in self.p.atoms if a.kind == "vectors" for t in self.callees(a)
                if not re.search("HardFault|NonMaskableInt|Reset", t.name())]
        while todo:
            a = todo.pop()
            if a.kind == "code" and a not in core and not GIVES_UP.search(a.name()):
                core.add(a)
                todo += self.callees(a)
        self.must = set(core)
        wanted = [a for a in self.code if any(x.search(n) for n in a.names for x in (URGENT, BUSES, SCREEN))] if self.c is Chip else []
        wanted += [a for a in self.code if SUMS.search(a.name())]
        known = collections.defaultdict(list)
        for a in self.code:
            known[tag(a.name())].append(a)
        # Written to run from RAM because it is an inner loop.
        wanted += [a for a in self.code if a.section != ".text"]
        wanted += [a for name in self.hot for a in known[name]]
        wanted += [a for a in self.code if a.size <= 64 and HELPERS.search(a.name())]
        room = self.c.CORE - HEADER - 27 * 1024      # for the tables, entries and constants
        used = sum(a.size + 3 & ~3 for a in core)
        for a in wanted:
            if a not in core and used + a.size <= room:
                core.add(a)
                used += a.size + 3 & ~3
        self.core = sorted(core, key=lambda a: a.at)
        self.core_constants = []
        pinned = {t for a in self.must if "9inside_h7" in a.name() for t in self.callees(a) if t.kind == "const"}
        drivers = {t for a in self.p.atoms if DRIVERS.search(a.name()) for t in (a, *self.callees(a))
                   if t.kind == "const" and (t is a or t.size <= 64)} if self.c is Chip else set()
        drivers |= {a for a in self.p.atoms if a.kind == "const" and SUMS.search(a.name())}
        # And the tables by which the rest finds them.
        drivers |= {a for a in self.p.atoms if a.kind == "const" and a.size <= 64 and self.c is Chip
                    and any(t.kind == "code" and DRIVERS.search(t.name()) for t in self.callees(a))}
        todo = [a for a in self.code if SCREEN.search(a.name())] if self.c is Chip else []
        while todo:
            new = {t for t in self.callees(todo.pop()) if t.kind == "const" and t.size <= 4096} - drivers
            drivers |= new
            todo += new
        for a in self.p.atoms:
            if a.kind == "const" and not RAW.search(a.name()) and (a in pinned or a in drivers or const_tag(a) in self.read_often):
                self.core_constants.append(a)
        for a in self.core:
            a.piece = -1
        # Those that leave the core, in any way.
        self.open = {a for a in core if not a.name().startswith("inside_") and
                     (self.p.jumps(a) or any(t.kind == "code" and t.piece != -1 for t in self.callees(a)))}
        calls = collections.defaultdict(list)
        for a in core:
            for t in self.callees(a):
                calls[t].append(a)
        todo = list(self.open)
        while todo:
            for a in calls[todo.pop()]:
                if a not in self.open and not a.name().startswith("inside_"):
                    self.open.add(a)
                    todo.append(a)

    def make_pieces(self):
        self.pieces, self.hint = [], []
        size = lambda atoms: sum(a.size + 3 & ~3 for a in atoms)  # noqa: E731
        known = collections.defaultdict(list)
        for a in self.code:
            if a.piece is None:
                known[tag(a.name())].append(a)
        for unit, tags in self.together:
            new = []
            for t in tags:
                new += known.pop(t, [])
            # Functions grow; then it takes two.
            while new:
                part = []
                while new and (not part or size(part) + new[0].size <= PIECE):
                    part.append(new.pop(0))
                self.pieces.append(part)
                self.hint.append(unit)
        # The rest never ran in the recordings: together with what it calls.
        rest = [a for v in known.values() for a in v]
        group = {a: [a] for a in rest}
        edges = collections.Counter()
        for a in rest:
            for t in self.callees(a):
                if t in group and t is not a:
                    edges[(a, t) if a.index < t.index else (t, a)] += 1
        for (a, b), _ in sorted(edges.items(), key=lambda x: (-x[1], x[0][0].index, x[0][1].index)):
            x, y = group[a], group[b]
            if x is not y and size(x) + size(y) <= PIECE:
                x += y
                for z in y:
                    group[z] = x
        loose = []
        for x in sorted({id(g): g for g in group.values()}.values(), key=lambda g: g[0].index):
            into = next((g for g in loose if size(g) + size(x) <= PIECE), None)
            if into is None:
                loose.append(list(x))
            else:
                into += x
            loose = loose[-40:] if len(loose) < 40 else loose
        seen = {a for g in loose for a in g}
        assert len(seen) == len(rest), "lost a function"
        self.pieces += loose
        self.hint += [None] * len(loose)
        assert len(self.pieces) <= MAX_PIECES, "too many pieces"
        for i, p in enumerate(self.pieces):
            for a in p:
                a.piece = i

    def direct(self, a, kind, t):
        """May a reference from `a` to the function `t` go straight there?"""
        if t.piece == -1 and t not in self.open:
            return True
        return kind in (CALL, JUMP24) and a is not None and a.piece == t.piece

    def make_entries(self):
        """Functions that something outside their piece wants to reach."""
        self.entries = {}
        for a in self.p.atoms:
            for _, kind, (t, add) in a.relocs:
                if isinstance(t, Atom) and t.kind == "code" and not self.direct(a, kind, t):
                    self.entries.setdefault((t, add | 1), len(self.entries))

    def place(self):
        c, p = self.c, self.p
        pages = [a for a in p.atoms if a.kind == "const" and a not in set(self.core_constants) and not RAW.search(a.name())]
        raw = [a for a in p.atoms if a.kind == "const" and RAW.search(a.name())]
        self.constants = pages
        # The core: vectors, tables, entries, code, constants, first values.
        vectors = [a for a in p.atoms if a.kind == "vectors"]
        self.first = first = min(a.at for a in vectors)
        self.vector_bytes = max(a.at + a.size for a in vectors) - first
        at = c.BASE + HEADER
        self.at_vectors = at
        at += self.vector_bytes

        def take(n, align=4):
            nonlocal at
            at = (at + align - 1) // align * align
            at += n
            return at - n

        self.at_handlers = take(self.vector_bytes)
        self.at_layout = take(40)
        self.at_functions = take(4 * len(self.entries))
        self.at_pieces = take((12 + HASHED) * len(self.pieces))
        self.cold_bytes = self.lay(pages, 0)
        self.n_pages = -(-self.cold_bytes // PAGE)
        self.at_pages = take(HASHED * self.n_pages)
        variables = [a for a in p.atoms if a.kind == "var"]
        given = [a for a in variables if a.section == ".data"]
        if c.ROOM:
            self.rooms = self.fill(variables)
        else:
            for a in variables:
                a.to = a.at
            ours = [a for a in variables if a.section in (".data", ".bss")]
            start = min(a.at for a in ours) & ~3
            self.rooms = [(start, (max(a.at + a.size for a in ours) + 3 & ~3) - start)]
        # Their first values, without the zeros: all of it is cleared first.
        spans = [(a, off, n) for a in given for off, n in self.spans(a)]
        self.at_copies = take(12 * (len(spans) + 1))
        self.at_clears = take(8 * (len(self.rooms) + 1))
        self.at_entries = take(8 * len(self.entries))
        for a in self.core:
            a.to = take(a.size, max(a.align, 4))
        for a in self.core_constants:
            a.to = take(a.size, a.align)
        self.values = [(a, off, take(n)) for a, off, n in spans]
        self.values_end = at
        self.core_end = at = (at + UNIT - 1) // UNIT * UNIT
        if at - c.BASE > c.CORE:
            raise SystemExit(f"inside.py: the core takes {at - c.BASE} of {c.CORE} bytes")
        self.work = at
        self.work_len = c.BASE + SIZE - PAGES - at
        self.place_pieces()
        # Outside: the core as the loader finds it, pieces, pages, the rest.
        out = c.WINDOW + (at - c.BASE)
        self.piece_from = []
        for x in self.pieces:
            self.piece_from.append(out)
            out += sum(a.size + 3 & ~3 for a in x)
        self.cold = out = (out + PAGE - 1) // PAGE * PAGE
        self.lay(pages, out)
        out += self.n_pages * PAGE
        for a in raw:
            a.to = out = (out + a.align - 1) // a.align * a.align
            out += a.size
        self.end = out + 15 & ~15

    @staticmethod
    def lay(atoms, at):
        start = at
        for a in atoms:
            at = (at + a.align - 1) // a.align * a.align
            a.to = at
            at += a.size
        return at - start

    def spans(self, a):
        """Runs of words that aren't all zero, or will hold an address."""
        places = {off // 4 for off, _, _ in a.relocs}
        words = [i for i in range((a.size + 3) // 4) if any(a.data[4 * i:4 * i + 4]) or i in places]
        out = []
        for i in words:
            if out and i <= sum(out[-1]) + 3:
                out[-1][1] = i + 1 - out[-1][0]
            else:
                out.append([i, 1])
        return [(4 * i, 4 * n) for i, n in out]

    def fill(self, variables):
        left = [[at, at + n] for at, n in self.c.ROOM]
        for a in sorted(variables, key=lambda a: (-a.size, a.at)):
            align = max(a.align, 4)
            for room in left:
                at = (room[0] + align - 1) // align * align
                if at + a.size <= room[1]:
                    a.to, room[0] = at, at + a.size
                    break
            else:
                raise SystemExit(f"inside.py: no room for the variable {a.name()} of {a.size} bytes")
        self.spare = [(b - a) for a, b in left]
        return [(at, n & ~3) for at, n in self.c.ROOM]

    def neighbours(self):
        """For each piece: others that probably run by turns with it."""
        near = [collections.Counter() for _ in self.pieces]
        reach = {}

        def goes_to(a):
            """The pieces that `a` calls, also by way of a table."""
            if a not in reach:
                reach[a] = set()
                for t in self.callees(a):
                    if t.kind == "code" and t.piece != -1:
                        reach[a].add(t.piece)
                    elif t.kind == "const" and t.size <= 64 or t.kind == "code" and t in self.open:
                        reach[a] |= goes_to(t)
            return reach[a]

        for a in self.code:
            to = goes_to(a)
            for p in to:
                if a.piece != -1 and p != a.piece:
                    near[a.piece][p] += 4
                    near[p][a.piece] += 4
                if len(to) <= 12:
                    for q in to:
                        if p != q:
                            near[p][q] += 1
        return near

    def place_pieces(self):
        units = self.work_len // UNIT
        need = [-(-sum(a.size + 3 & ~3 for a in x) // UNIT) for x in self.pieces]
        assert max(need) <= units, "one function is larger than the work area"
        # Those with a hint have one from a recording.  The others stay off
        # the pieces that they call, that call them, or that a function calls
        # as well as them, as far as there is room.
        near = self.neighbours()
        use, first = [0] * units, [None] * len(need)

        def put(i, at):
            first[i] = at
            for u in range(at, at + need[i]):
                use[u] += 1

        for i, hint in enumerate(self.hint):
            if hint is not None:
                put(i, min(hint, units - need[i]))
        for i in sorted((i for i in range(len(need)) if first[i] is None), key=lambda i: -sum(near[i].values())):
            bad = [0] * units
            for j, weight in near[i].items():
                if first[j] is not None:
                    for u in range(first[j], first[j] + need[j]):
                        bad[u] += weight
            n = need[i]
            put(i, min(range(units - n + 1), key=lambda u: (sum(bad[u:u + n]), max(use[u:u + n]), sum(use[u:u + n]))))
        self.at = [self.work + at * UNIT for at in first]
        for x, at in zip(self.pieces, self.at):
            for a in x:
                a.to = at
                at += a.size + 3 & ~3

    # The bytes

    def new(self, a, kind, t, add):
        """Where a reference from `a` has to point now."""
        if t is None:
            return add
        if not isinstance(t, Atom):
            return self.names[t] + add & 0xFFFFFFFF
        if t.kind == "code" and not self.direct(a, kind, t):
            return self.at_entries + 8 * self.entries[t, add | 1] + 1
        return t.to + add

    def moved(self, a):
        """The bytes of an atom in its new place."""
        data = bytearray(a.data)
        for off, kind, (t, add) in a.relocs:
            write_field(kind, data, off, a.to + off, self.new(a, kind, t, add))
        return data

    def write(self):
        c, p = self.c, self.p
        handler = next(a for a in p.atoms if a.kind == "vectors" and a.at <= self.first + 12 < a.at + a.size)
        fault = next(g for off, _, g in handler.relocs if handler.at + off == self.first + 12)
        # Names from the linker script.  Start-up finds nothing to do: it has
        # been done before.
        self.names = {s[0]: s[1] for s in p.elf.symbols if s[3] == 0 and s[0] and not s[0].startswith("$")}
        for n in ("__sbss", "__ebss", "__sdata", "__edata", "__sidata"):
            self.names[n] = self.rooms[0][0]
        for n in ("__veneer_base", "__veneer_limit", "__svector_table", "__vector_table"):
            self.names.pop(n, None)
        self.names.update(
            __inside_layout=self.at_layout, __inside_functions=self.at_functions, __inside_base=c.BASE,
            __inside_work=self.work, __inside_work_len=self.work_len, __inside_vectors=self.at_handlers,
            __inside_fault=self.new(None, ABS32, *fault))
        core = bytearray(self.core_end - c.BASE)

        def put(at, data):
            core[at - c.BASE:at - c.BASE + len(data)] = data

        # The program's own handlers, and in front of them ours.
        handlers = bytearray(self.vector_bytes)
        for a in (a for a in p.atoms if a.kind == "vectors"):
            a.to = self.at_handlers + a.at - self.first
            handlers[a.at - self.first:][:0] = b""
            handlers[a.at - self.first:a.at - self.first + a.size] = self.moved(a)
        stack, start = u32(handlers, 0), u32(handlers, 4)
        ours = {n: self.by[n].to | 1 for n in ("inside_start", "inside_isr", "inside_fault")}
        vectors = [u32(handlers, i) and ours["inside_isr"] for i in range(0, len(handlers), 4)]
        vectors[:4] = [stack, ours["inside_start"], u32(handlers, 8), ours["inside_fault"]]
        put(self.at_handlers, handlers)
        put(self.at_vectors, struct.pack(f"<{len(vectors)}I", *vectors))
        for (t, add), n in self.entries.items():
            at = t.to + add
            put(self.at_functions + 4 * n, struct.pack("<I", at - c.BASE | (IN_CORE if t.piece == -1 else t.piece) << 18))
            code = bytearray(t32(0xF240, 0x0C00) + t32(0xF000, 0x9000))  # movw ip, n; b.w inside_enter
            write_field(MOVW, code, 0, 0, n)
            write_field(JUMP24, code, 4, self.at_entries + 8 * n + 4, self.by["inside_enter"].to)
            put(self.at_entries + 8 * n, code)
        for a in self.core + self.core_constants:
            put(a.to, self.moved(a))
        for i, (a, off, at) in enumerate(self.values):
            value = bytes(self.moved(a)).ljust(a.size + 3 & ~3, b"\0")
            end = self.values[i + 1][2] if i + 1 < len(self.values) else self.values_end
            put(at, value[off:off + end - at])
            put(self.at_copies + 12 * i, struct.pack("<3I", a.to + off, at, end - at))
        for i, r in enumerate(self.rooms):
            put(self.at_clears + 8 * i, struct.pack("<2I", *r))
        out = bytearray(self.end - c.WINDOW)
        for i, (x, at, source) in enumerate(zip(self.pieces, self.at, self.piece_from)):
            code = b"".join(bytes(self.moved(a)).ljust(a.size + 3 & ~3, b"\0") for a in x)
            out[source - c.WINDOW:source - c.WINDOW + len(code)] = code
            put(self.at_pieces + (12 + HASHED) * i, struct.pack("<3I", source, at, len(code)) + self.hash(code))
        for a in self.p.atoms:
            if a.kind == "const" and a.to >= c.WINDOW:
                out[a.to - c.WINDOW:a.to - c.WINDOW + a.size] = self.moved(a)
        for i in range(self.n_pages):
            at = self.cold - c.WINDOW + i * PAGE
            put(self.at_pages + HASHED * i, self.hash(out[at:at + PAGE]))
        put(self.at_layout, struct.pack("<10I", c.BASE, self.work, c.WINDOW, self.at_pieces, self.cold, self.n_pages,
                                        self.at_pages, self.at_copies, self.at_clears, start))
        out[HEADER:len(core)] = core[HEADER:]
        self.image = bytes(out[HEADER:])

    @staticmethod
    def hash(data):
        d = hashlib.sha256(data).digest()
        return struct.pack("<8I", *struct.unpack(">8I", d))

    def save(self, path):
        """As a small ELF file, which the signing tools know."""
        at = self.c.WINDOW + HEADER
        head = struct.pack("<16sHHIIIIIHHHHHH", b"\x7fELF\x01\x01\x01", 2, 40, 1, at, 52, 0, 0x05000400, 52, 32, 1, 40, 0, 0)
        head += struct.pack("<8I", 1, 1024, at, at, len(self.image), len(self.image), 5, 1024)
        pathlib.Path(path).write_bytes(head.ljust(1024, b"\0") + self.image)
        pathlib.Path(str(path) + ".json").write_text(json.dumps(self.about()))

    def about(self):
        """For tests and tuning: where everything is."""
        return dict(
            base=self.c.BASE, work=self.work, window=self.c.WINDOW, cold=self.cold, pages=self.n_pages,
            pieces=[(f, a, sum(x.size + 3 & ~3 for x in p)) for f, a, p in zip(self.piece_from, self.at, self.pieces)],
            functions={n: (a.to, a.piece) for a in self.code for n in a.names},
            constants={a.name(): (a.to, a.size) for a in self.p.atoms if a.kind == "const"},
            variables={n: a.to + off for n, (a, off) in self.p.fixed.items() if a.kind == "var"})

    def report(self):
        size = lambda atoms: sum(a.size for a in atoms)  # noqa: E731
        print(f"core {self.core_end - self.c.BASE} bytes: code {size(self.core)}, constants {size(self.core_constants)}, "
              f"{len(self.entries)} entries {12 * len(self.entries)}, pieces' table {44 * len(self.pieces)}, "
              f"pages' table {32 * self.n_pages}, first values {self.values_end - min([v[2] for v in self.values], default=self.values_end)}")
        print(f"{len(self.pieces)} pieces, {size(a for p in self.pieces for a in p)} bytes, in a work area of {self.work_len}")
        print(f"{self.n_pages} pages of constants")
        if self.c.ROOM:
            print(f"variables: {size(a for a in self.p.atoms if a.kind == 'var')} bytes, left over {self.spare}")


def cut(elf, out, emulator=False, report=False):
    c = Cut(Program(elf), Emulator if emulator else Chip)
    c.save(out)
    if report:
        c.report()
    return c


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("cut")
    c.add_argument("elf")
    c.add_argument("out")
    c.add_argument("--emulator", action="store_true")
    c.add_argument("--report", action="store_true")
    a = p.parse_args()
    if a.cmd == "cut":
        cut(a.elf, a.out, a.emulator, a.report)


if __name__ == "__main__":
    sys.exit(main())
