#!/usr/bin/env python3
"""Find out which functions belong together, for inside.py.

    inside_profile.py record DIR WHAT...     run the firmware in QEMU and record it
    inside_profile.py make DIR               write inside-profile.txt from all of DIR
    inside_profile.py reads DIR WHAT...      then count what is still read from outside
    inside_profile.py make DIR               and once more, to keep that inside too

WHAT: boot, mldsa, kem, p384, rsa, mofn; each takes a minute or two, and can
run beside the others.  Needed only when the firmware has changed so much
that it has become slow: without a good inside-profile.txt everything still
works.  Needs QEMU's qemu-plugin.h, in $QEMU_PLUGIN_DIR if not in
/usr/include, and glib (libglib2.0-dev).

What the recordings say, and what is made of it:

 * Functions that call each other most go into one piece of up to 4 KB.
 * Pieces that run by turns go to different places in the work area.
 * Small functions that run most often stay in the core, and so do the
   constants that are read most often for their size.
"""
import array
import bisect
import collections
import ctypes
import json
import os
import pathlib
import re
import socket
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE / "tests"), str(HERE / "../stm32u5/tests")]
import inside  # noqa: E402

ELF = HERE / "target/thumbv7em-none-eabihf/release/emu-h7"
MOST = 120_000_000                       # function changes in a recording
CORE = int(os.environ.get("CORE", 16000))  # bytes of often used functions in the core
WORK = int(os.environ.get("WORK", 112)) << 10  # a little less than the work area has
CONSTANTS = 8 << 10                      # bytes of constants in the core
# Only in the emulator.
EMULATOR = re.compile(r"emu_h7|emu_hw")


def library(where, plugin=False):
    so = pathlib.Path(where) / ("record.so" if plugin else "play.so")
    source = HERE / "inside/record.c"
    if not so.exists() or so.stat().st_mtime < source.stat().st_mtime:
        flags = []
        if plugin:
            flags = subprocess.run(["pkg-config", "--cflags", "glib-2.0"], capture_output=True, text=True).stdout.split()
            flags += ["-DPLUGIN", "-I" + os.environ.get("QEMU_PLUGIN_DIR", "/usr/include")]
        new = so.with_suffix(f".{os.getpid()}")
        subprocess.run(["gcc", "-O2", "-shared", "-fPIC", *flags, str(source), "-o", str(new)], check=True)
        new.rename(so)
    return so


def functions(program):
    return [a for a in program.atoms if a.kind == "code" and a.size and a.section == ".text"]


def image(elf, out):
    """The program as it was linked, signed, without inside.py's work."""
    import board
    h7 = board._h7
    h7.inside.cut = lambda elf, out, **_: (pathlib.Path(out).write_bytes(pathlib.Path(elf).read_bytes()),
                                           pathlib.Path(f"{out}.json").write_text("{}"))
    h7.for_emulator()
    sys.argv = ["image.py", "make", str(elf), str(out), "--key", board.KEY, "--security", "3", "--release", "2.3.0"]
    h7.image.main()
    return pathlib.Path(out).read_bytes()


def work(what, img, where):
    """Use the emulated boards for `what`.  The first one is recorded."""
    import board
    import test_emulated as t
    if what == "mofn":
        import test_threshold as T
        made = [board.Board(img, number=n, starts=False) for n in range(1, 4)]
        for d in made:
            d.wait_up(200)
            T.set_up(d)
        k = T.mofn.make([T.hsm(d) for d in made], 2, "Lab root", str(where / "lab.mofn"), print)
        T.ca.root(T.mofn.Group(k, [T.hsm(d) for d in made[:2]]), 0, "Lab Root", 365)
    else:
        made = [board.Board(img, number=1, starts=False)]
        d = made[0]
        d.wait_up(200)
        d.select()
        d.initialize()
        t.back(d)
        kind = dict(mldsa=t.MLDSA, kem=t.MLKEM1024, p384=t.P384, rsa=t.RSA2048).get(what)
        if kind:
            key = t.generate(d, 1, kind)
            t.check(d, 1, kind, key)
            t.check(d, 1, kind, key)
    s = socket.socket(socket.AF_UNIX)
    s.connect(made[0].monitor)
    s.sendall(b"quit\n")
    made[0].p.wait(20)
    for d in made:
        d.close()


def watched(args_for_first):
    """Start the first emulator with these arguments too."""
    import board
    new, first = board.subprocess.Popen, [True]

    def popen(args, **k):
        if "qemu-system-arm" in args and first:
            first.clear()
            args = args + args_for_first
        return new(args, **k)

    board.subprocess.Popen = popen


def reads(where, what):
    import board
    about = where / f"{what}.cut"
    inside.cut(ELF, about, emulator=True)
    about = json.loads(pathlib.Path(f"{about}.json").read_text())
    atoms = {a.name(): a for a in inside.Program(ELF).atoms if a.kind == "const"}
    places = sorted((at, size, name) for name, (at, size) in about["constants"].items())
    img = board.make(3)
    with tempfile.TemporaryDirectory() as t:
        pipe = f"{t}/log"
        os.mkfifo(pipe)
        count = "{c[$2]++} END{for(a in c) print a,c[a]}"
        p = subprocess.Popen(f"grep -o 'MMFAR 0x[0-9a-f]*' {pipe} | awk '{count}'", shell=True, stdout=subprocess.PIPE, text=True)
        watched(["-d", "int", "-D", pipe])
        work(what, img, where)
        out = p.communicate()[0]
    total = {}
    for line in out.splitlines():
        at, times = line.split()
        i = bisect.bisect(places, (int(at, 16), 1 << 32, "")) - 1
        if i >= 0 and int(at, 16) < places[i][0] + places[i][1]:
            a = atoms[places[i][2]]
            tag = inside.const_tag(a)
            total[tag] = (total.get(tag, (0, 0))[0] + int(times), a.size)
    (where / f"{what}.reads").write_text(json.dumps(total))


def record(where, what):
    where.mkdir(parents=True, exist_ok=True)
    so = library(where, plugin=True)
    fs = functions(inside.Program(ELF))
    ids = array.array("H", [0xFFFE]) * (1 << 18)
    for i, a in enumerate(fs):
        for w in range((a.at - 0x60000000) >> 2, (a.at - 0x60000000 + a.size + 3) >> 2):
            ids[w] = i
    names = json.dumps([inside.tag(a.name()) for a in fs])
    ids_at = where / f"{what}.ids"
    ids_at.write_bytes(ids.tobytes())
    img = image(ELF, where / f"{what}.image")
    watched(["-plugin", f"{so},map={ids_at},base=60000000,most={MOST},out={where / what}.seq"])
    work(what, img, where)
    (where / f"{what}.names").write_text(names)


def make(where):
    import numpy as np
    lib = ctypes.CDLL(str(library(where)))
    lib.squash.restype = lib.play.restype = ctypes.c_long
    ptr = lambda a: a.ctypes.data_as(ctypes.c_void_p)  # noqa: E731
    fs = functions(inside.Program(ELF))
    tags = [inside.tag(a.name()) for a in fs]
    runs = {}
    for p in sorted(where.glob("*.names")):
        if json.loads(p.read_text()) != tags:
            raise SystemExit(f"{p}: recorded with another build")
        runs[p.stem] = np.fromfile(p.with_suffix(".seq"), np.uint16)
    n = len(fs)
    size = np.array([a.size + 3 & ~3 for a in fs], np.int64)
    follows = np.zeros((n, n), np.uint32)
    for t in runs.values():
        lib.follows(ptr(t), ctypes.c_long(len(t)), n, ptr(follows))
    follows = follows.astype(np.int64)
    follows += follows.T
    heat = follows.sum(1)
    emulator = np.array([bool(EMULATOR.search(a.name())) for a in fs])
    always = np.array([bool(inside.ALWAYS.search(a.name())) for a in fs])

    # The core: most changes of function per byte first.
    core, used = [], 0
    for i in np.argsort(-heat / np.maximum(size, 32), kind="stable"):
        if heat[i] and not emulator[i] and not always[i] and used + size[i] <= CORE:
            core.append(int(i))
            used += size[i]
    stays = always.copy()
    stays[core] = True

    # Pieces: join the two groups with the most between them, while they fit.
    group, of, big = {i: [i] for i in range(n)}, list(range(n)), size.copy()
    a, b = np.nonzero(np.triu(follows, 1))
    ok = ~stays[a] & ~stays[b] & (emulator[a] == emulator[b])
    a, b = a[ok], b[ok]
    for k in np.argsort(-follows[a, b], kind="stable"):
        x, y = of[a[k]], of[b[k]]
        if x != y and big[x] + big[y] <= inside.PIECE:
            if len(group[x]) < len(group[y]):
                x, y = y, x
            for m in group[y]:
                of[m] = x
            group[x] += group.pop(y)
            big[x] += big[y]
    pieces = [g for r, g in group.items() if not stays[r] and heat[g].any()]
    c = len(pieces)
    sizes = np.array([size[g].sum() for g in pieces], np.uint32)
    which = np.full(65536, 0xFFFF, np.uint16)
    for i, g in enumerate(pieces):
        which[g] = i
    short = {}
    for name, t in runs.items():
        o = np.empty(len(t), np.uint16)
        short[name] = o[:lib.squash(ptr(t), ctypes.c_long(len(t)), ptr(which), ptr(o))].copy()

    # Places: the most wanted first, each where it is least in the way.
    way = np.zeros((c, c), np.uint32)
    for t in short.values():
        lib.between(ptr(t), ctypes.c_long(len(t)), c, ptr(sizes), WORK, ptr(way))
    way = way.astype(np.float64)
    way += way.T
    units = WORK // inside.UNIT
    need = -(-sizes.astype(np.int64) // inside.UNIT)
    at, done = np.zeros(c, np.uint32), []
    for p in np.argsort(-way.sum(1), kind="stable"):
        cost = np.zeros(units + 1)
        for q in done:
            if way[p, q]:
                first = at[q] // inside.UNIT
                cost[max(0, int(first) - int(need[p]) + 1)] += way[p, q]
                cost[int(first + need[q])] -= way[p, q]
        at[p] = np.argmin(np.cumsum(cost)[:units - need[p] + 1]) * inside.UNIT
        done.append(p)
    for name, t in short.items():
        loads = np.zeros(c, np.uint32)
        size_all = lib.play(ptr(t), ctypes.c_long(len(t)), c, ptr(at), ptr(sizes), inside.UNIT, ptr(loads))
        print(f"{name}: {loads.sum()} pieces brought in, {size_all >> 10} KB")
    order = sorted(range(c), key=lambda p: (at[p], p))
    # Constants: as they were read by the last cut, and those it had already.
    often = collections.Counter()
    sizes_of = {}
    for p in where.glob("*.reads"):
        for t, (times, size_of) in json.loads(p.read_text()).items():
            often[t] += times
            sizes_of[t] = size_of
    keep, room = list(inside.read_profile(inside.PROFILE)[1]) if often else [], CONSTANTS
    known = {inside.const_tag(a): a.size for a in inside.Program(ELF).atoms if a.kind == "const"}
    keep = [t for t in keep if t in known]
    room -= sum(known[t] for t in keep)
    for t in sorted(often, key=lambda t: -often[t] / max(sizes_of[t], 32)):
        if often[t] > 500 and t not in keep and known.get(t, 1 << 30) <= room:
            keep.append(t)
            room -= known[t]
    lines = [json.dumps(["core", *dict.fromkeys(tags[i] for i in core)])]
    lines.append(json.dumps(["constants", *keep]))
    lines += [json.dumps([int(at[p]) // inside.UNIT, *dict.fromkeys(tags[i] for i in pieces[p])]) for p in order]
    inside.PROFILE.write_text("\n".join(lines) + "\n")
    print(f"{used} bytes for the core, {c} pieces of {sizes.sum()} bytes")


def main():
    if len(sys.argv) > 3 and sys.argv[1] in ("record", "reads"):
        for what in sys.argv[3:]:
            dict(record=record, reads=reads)[sys.argv[1]](pathlib.Path(sys.argv[2]).resolve(), what)
    elif len(sys.argv) == 3 and sys.argv[1] == "make":
        make(pathlib.Path(sys.argv[2]).resolve())
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
