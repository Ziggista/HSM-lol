#!/usr/bin/env python3
"""Choose what goes into the firmware: modules, presets and ready-made images.

    modules.py list                        modules, boards and presets
    modules.py show v3 rsa piv             features, size of the key store
    modules.py show v3 --preset ca
    modules.py check                       modules.toml agrees with the source
    modules.py build OUT [--board v3] [--kind bench] [--only rsa+piv] [--jobs 4]
    modules.py test RESULTS.json [--only rsa+piv] [--jobs 4]

`build` makes every allowed choice for every board (or only the ones named,
which may have modules that are switched off, such as `deprecated`)
and OUT/index.json, which the web picker (picker/) reads.  Two kinds:

    bench    runs on a new, open board, with a storage key anyone can look up:
             throwaway keys only
    release  for a locked board; its owner signs it first

`test` runs the unit tests and the emulated board's tests for every choice
and once with the switched-off modules in (about an hour; needs qemu-system-arm and pytest).

`build` needs a clean checkout, `cryptography` 46+, arm-none-eabi-gcc, picotool
(--picotool, PICOTOOL or the PATH; no signing needed) and two test keys that
are kept out of git: HSM_RELEASE_SEED (32 bytes, signs the self-check) and
HSM_U5_TEST_KEY (NAME of NAME.seed, for version 5's bench images).

The list itself is firmware/modules.toml; docs/MODULES.md explains it.
"""
import argparse
import concurrent.futures
import hashlib
import itertools
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import threading
import tomllib
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "thumbv8m.main-none-eabihf"
KINDS = ("bench", "release")
CATALOG = tomllib.loads((ROOT / "firmware/modules.toml").read_text())
MODULES = {m["id"]: m for m in CATALOG["module"]}
BOARDS = {b["id"]: b for b in CATALOG["board"]}
PRESETS = {p["id"]: p for p in CATALOG["preset"]}
OPTIONAL = [i for i, m in MODULES.items() if not m.get("always") and not m.get("only")]


# ─── Choices ─────────────────────────────────────────────────────────────────

def problems(chosen, kind="release"):
    """Why these modules can't be built together; empty if they can."""
    out = []
    for i in chosen:
        if i not in OPTIONAL:
            out.append(f"{i} is not an optional module")
            continue
        m = MODULES[i]
        out += [f"{i} needs {n}" for n in m.get("needs", []) if n not in chosen]
        out += [f"{i} and {c} exclude each other" for c in m.get("clashes", []) if c in chosen and i < c]
        # A bench board is for trying things out, not for a policy.
        if kind == "bench" and m.get("restricts"):
            out.append(f"{i} is only in release images")
    return out


def choices(kind, off=False):
    """Every allowed choice, in the order of modules.toml; `off`: also those
    with modules that are switched off."""
    for n in range(len(OPTIONAL) + 1):
        for c in itertools.combinations(OPTIONAL, n):
            if not problems(c, kind) and (off or not any(MODULES[i].get("off") for i in c)):
                yield c


def ordered(chosen):
    unknown = [i for i in chosen if i not in OPTIONAL]
    if unknown:
        sys.exit(f"no optional module called {', '.join(unknown)} (see `modules.py list`)")
    return tuple(i for i in OPTIONAL if i in chosen)


def label(chosen):
    return "+".join(chosen) or "base"


def features(chosen):
    """Cargo features of the modules."""
    return [m["feature"] for i, m in MODULES.items() if m.get("always") or i in chosen]


def run(cmd, **k):
    r = subprocess.run([str(c) for c in cmd], text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **k)
    if r.returncode:
        raise RuntimeError(f"{' '.join(map(str, cmd))}\n{r.stdout[-3000:]}")
    return r.stdout


def layout(*args):
    host = re.search(r"host: (\S+)", run(["rustc", "-vV"])).group(1)
    env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}
    out = subprocess.run(["cargo", "run", "-q", "-p", "pico2hsm-layout", "--features", "std", "--target", host, "--", *args],
                         cwd=ROOT, env=env, text=True, stdout=subprocess.PIPE, check=True)
    return out.stdout.strip()


def key_room(board, chosen):
    return int(layout("keys", BOARDS[board]["layout"], *(a for a in ("piv", "openpgp") if a in chosen)))


# ─── check ───────────────────────────────────────────────────────────────────

def check():
    bad = []
    cargo = tomllib.loads((ROOT / "firmware/Cargo.toml").read_text())["features"]
    u5 = {p: tomllib.loads((ROOT / f"stm32u5/{p}/Cargo.toml").read_text())["features"] for p in ("app", "emu")}
    rust = (ROOT / "firmware/src/modules.rs").read_text()
    table = {f: int(c, 16) for c, f in re.findall(r'^    (0x[0-9A-Fa-f]+) "([a-z0-9-]+)"$', rust, re.M)}
    if table != {m["feature"]: m["code"] for m in MODULES.values()}:
        bad.append("firmware/src/modules.rs and firmware/modules.toml list different modules or codes")
    for i, m in MODULES.items():
        if m["feature"] not in cargo:
            bad.append(f"{i}: firmware/Cargo.toml has no feature {m['feature']}")
        if m.get("always"):
            continue
        bad += [f"{i}: `lose` is missing"] if not m.get("lose") else []
        if board := m.get("only"):
            bad += [f"{i}: a board here has it, so `only` is wrong"] if board in (b["feature"] for b in BOARDS.values()) else []
            for p in ("app", "emu"):
                h7 = tomllib.loads((ROOT / f"stm32h7/{p}/Cargo.toml").read_text())["features"]
                if h7.get(m["feature"]) != [f"pico2hsm-firmware/{m['feature']}"]:
                    bad.append(f"{i}: stm32h7/{p}/Cargo.toml doesn't pass on {m['feature']}")
            continue
        for p, f in u5.items():
            if f.get(m["feature"]) != [f"pico2hsm-firmware/{m['feature']}"]:
                bad.append(f"{i}: stm32u5/{p}/Cargo.toml doesn't pass on {m['feature']}")
        bad += [f"{i}: no module {x}" for x in m.get("needs", []) + m.get("clashes", []) if x not in MODULES]
        bad += [f"{i}: {c} doesn't exclude it in turn" for c in m.get("clashes", []) if i not in MODULES[c].get("clashes", [])]
    bad += [f"board {i}: no feature {b['feature']}" for i, b in BOARDS.items() if b["feature"] not in cargo]
    for i, p in PRESETS.items():
        bad += [f"preset {i}: {x}" for x in problems(p["modules"], "bench")]
        bad += [f"preset {i}: {x} is switched off" for x in p["modules"] if MODULES[x].get("off")]
    if bad:
        sys.exit("\n".join(bad))
    print(f"{len(MODULES)} modules, {len(PRESETS)} presets: everything agrees")


# ─── build ───────────────────────────────────────────────────────────────────

def cargo_build(where, package, feats, target_dir, bin_name):
    """A release build whose bytes don't depend on the folder."""
    cargo_home = os.environ.get("CARGO_HOME", os.path.expanduser("~/.cargo"))
    pairs = [(ROOT, "/src"), (cargo_home, "/cargo"), (run(["rustc", "--print", "sysroot"]).strip(), "/rust"), (target_dir, "/build")]
    env = {k: v for k, v in os.environ.items() if k not in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS") and not k.startswith(("PICO2HSM_", "HSM_"))}
    env |= {"CARGO_TARGET_DIR": str(target_dir), "SOURCE_DATE_EPOCH": "0", "DEFMT_LOG": "off", "CARGO_INCREMENTAL": "0"}
    env["CFLAGS_thumbv8m_main_none_eabihf"] = " ".join(f"-ffile-prefix-map={a}={b}" for a, b in pairs)
    flags = ",".join(f'"--remap-path-prefix={a}={b}"' for a, b in pairs)
    run(["cargo", "build", "--release", "--locked", "-p", package, "--no-default-features", "--features", ",".join(feats),
         "--config", f"target.{TARGET}.rustflags=[{flags}]"], cwd=where, env=env)
    return target_dir / TARGET / "release" / bin_name


def zip_up(folder, out):
    """The same files give the same bytes."""
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in sorted(folder.iterdir()):
            info = zipfile.ZipInfo(f.name, (2026, 1, 1, 0, 0, 0))
            info.compress_type, info.external_attr = zipfile.ZIP_DEFLATED, 0o644 << 16
            z.writestr(info, f.read_bytes())


def steps(board, kind, chosen):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    return [s.replace("{want}", label(chosen)).replace("{version}", version) for s in BOARDS[board][kind]["steps"]]


WARNING = {
    "bench": "**For throwaway keys only.** It runs on an open board, and the key that protects its storage is public.",
    "release": "Unsigned. It runs only on a locked board, once that board's owner has signed it.",
}


def readme(board, kind, chosen, commit):
    names = [m["name"] for i, m in MODULES.items() if m.get("always") or i in chosen]
    return "\n".join([
        f"# HSM firmware for {BOARDS[board]['name'].lower()} ({BOARDS[board]['chip']})", "",
        f"With: {', '.join(names)}. Room for {key_room(board, chosen)} CA keys with certificates.", "",
        WARNING[kind], "", "No image has run on a real board yet, only in emulators.", "",
        *(f"{n}. {s}" for n, s in enumerate(steps(board, kind, chosen), 1)), "",
        f"The tools and documents are in the source, commit {commit}.", ""])


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class Builder:
    def __init__(self, out, picotool):
        self.out, self.picotool = out, picotool
        self.seed = pathlib.Path(self.need("HSM_RELEASE_SEED")).resolve()
        if run(["git", "status", "--porcelain"], cwd=ROOT).strip() and os.environ.get("ALLOW_DIRTY") != "1":
            sys.exit("commit your changes first")
        self.commit = run(["git", "rev-parse", "HEAD"], cwd=ROOT).strip()
        self.local, self.count, self.lock = threading.local(), itertools.count(), threading.Lock()

    @staticmethod
    def need(name):
        return os.environ.get(name) or sys.exit(f"set {name} (see modules.py --help)")

    def folder(self):
        """This worker's own target folder: Cargo locks a shared one."""
        if not hasattr(self.local, "dir"):
            with self.lock:
                self.local.dir = ROOT / "target/modules" / str(next(self.count))
            self.local.dir.mkdir(parents=True, exist_ok=True)
        return self.local.dir

    @staticmethod
    def empty(folder):
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir()
        return folder

    def release_info(self, folder, feats):
        gcc = run(["arm-none-eabi-gcc", "--version"]).splitlines()[0]
        (folder / "build-info.txt").write_text(
            f"commit:   {self.commit}\nfeatures: {','.join(feats)}\nrust:     {run(['rustc', '--version']).strip()}\nC:        {gcc}\n")
        names = sorted(f for f in folder.iterdir())
        (folder / "SHA256SUMS").write_text("".join(f"{sha256(f)}  {f.name}\n" for f in names))

    def v3(self, kind, chosen, work):
        feats = [BOARDS["v3"]["feature"], *features(chosen)]
        if kind == "release":
            env = os.environ | {"FEATURES": ",".join(feats), "BUILD_DIR": str(work / "v3"), "PYTHON": sys.executable}
            made = work / "made"
            shutil.rmtree(made, ignore_errors=True)
            run(["tools/release.sh", made, "--key", self.seed], cwd=ROOT, env=env)
            return made, (made / f"pico2hsm-{feats[0]}-unsigned.bin").stat().st_size
        elf = cargo_build(ROOT, "pico2hsm-firmware", [*feats, "insecure-dev-keystore", "bench-log"], work / "v3", "pico2hsm")
        copy = work / "bench.elf"
        shutil.copy(elf, copy)
        run([sys.executable, "tools/sign-firmware.py", copy, "--key", self.seed], cwd=ROOT)
        run([sys.executable, "tools/sign-firmware.py", copy, "--flat", work / "bench.bin"], cwd=ROOT)
        made = self.empty(work / "made")
        run([self.picotool, "partition", "create", ROOT / "boards/pt_2m.json", made / "1-flash-layout.uf2"])
        run([self.picotool, "uf2", "convert", copy, made / "2-firmware.uf2", "--family", "rp2350-arm-s"])
        return made, (work / "bench.bin").stat().st_size

    def v5(self, kind, chosen, work):
        feats = [f for f in features(chosen) if f != "mldsa"]  # always on there
        where = ROOT / "stm32u5"
        image = work / "image.bin"
        elf = cargo_build(where, "hsm-u5", feats + (["dev"] if kind == "bench" else []), work / "v5", "hsm-u5")
        key = self.need("HSM_U5_TEST_KEY")
        version = tomllib.loads((where / "Cargo.toml").read_text())["workspace"]["package"]["version"]
        # The size with every signature in place; for a release, only that.
        run([sys.executable, "image.py", "make", elf, image, "--key", key, "--security", "1", "--release", version,
             "--self-check-seed", self.seed], cwd=where)
        if kind == "bench":
            loader = cargo_build(where, "loader-u5", [], work / "loader", "loader-u5")
            made = self.empty(work / "made")
            run([sys.executable, "image.py", "bench", loader, image, made / "firmware.bin"], cwd=where)
            return made, image.stat().st_size
        made = self.empty(work / "made")
        shutil.copy(elf, made / "hsm-u5.elf")
        run([sys.executable, "tools/sign-firmware.py", made / "hsm-u5.elf", "--key", self.seed, "--board", "stm32u5"], cwd=ROOT)
        self.release_info(made, feats)
        return made, image.stat().st_size

    def one(self, board, kind, chosen):
        name = f"hsm-{board}-{kind}-{label(chosen).replace('+', '-')}"
        made, size = getattr(self, board)(kind, chosen, self.folder())
        (made / "README.md").write_text(readme(board, kind, chosen, self.commit))
        path = self.out / f"{name}.zip"
        zip_up(made, path)
        print(f"{name}: {size} bytes", flush=True)
        return {"board": board, "kind": kind, "modules": list(chosen), "size": size,
                "file": path.name, "bytes": path.stat().st_size, "sha256": sha256(path)}


def build(a):
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    wanted = [ordered(s.split("+") if s != "base" else []) for s in a.only or []]
    for w in wanted:
        if problems(w):
            sys.exit("; ".join(problems(w)))
    jobs = [(b, k, c) for b in a.board or BOARDS for k in a.kind or KINDS for c in choices(k, bool(wanted)) if not wanted or c in wanted]
    b = Builder(out, a.picotool)
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        builds = [f.result() for f in [pool.submit(b.one, *j) for j in jobs]]
    slot = {"v3": int(layout("slot-size", BOARDS["v3"]["layout"])), "v5": 103 * 8192}
    room = {(i, piv, pgp): key_room(i, [x for x, on in (("piv", piv), ("openpgp", pgp)) if on])
            for i in BOARDS for piv in (False, True) for pgp in (False, True)}
    for x in builds:
        x["keys"] = room[x["board"], "piv" in x["modules"], "openpgp" in x["modules"]]
        if x["size"] > slot[x["board"]]:
            sys.exit(f"{x['file']}: {x['size']} bytes don't fit the slot of {slot[x['board']]}")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    index = {"format": 1, "version": version, "commit": b.commit, "modules": [m for m in CATALOG["module"] if not m.get("only")], "presets": CATALOG["preset"],
             "boards": [x | {"slot": slot[x["id"]]} for x in CATALOG["board"]], "builds": builds}
    (out / "index.json").write_text(json.dumps(index, indent=1) + "\n")
    files = sorted(f for f in out.iterdir() if f.is_file() and f.name != "SHA256SUMS")
    (out / "SHA256SUMS").write_text("".join(f"{sha256(f)}  {f.name}\n" for f in files))
    print(f"{len(builds)} images in {out}")


# ─── test ────────────────────────────────────────────────────────────────────

class Tester:
    """Every choice: the firmware's unit tests for each board, then the whole
    firmware on an emulated processor (stm32u5/emu; the version 5 board's
    program without its pins and flash controller)."""

    def __init__(self):
        self.host = re.search(r"host: (\S+)", run(["rustc", "-vV"])).group(1)
        self.local, self.count, self.lock = threading.local(), itertools.count(), threading.Lock()
    folder = Builder.folder

    def unit(self, board, chosen, work):
        feats = [BOARDS[board]["feature"], *features(chosen)]
        env = os.environ | {"CARGO_TARGET_DIR": str(work / f"unit-{board}"), "CARGO_PROFILE_TEST_DEBUG": "0", "CARGO_INCREMENTAL": "0"}
        out = run(["cargo", "test", "-q", "--manifest-path", "firmware/Cargo.toml", "--lib", "--no-default-features",
                   "--features", ",".join(feats), "--target", self.host], cwd=ROOT, env=env)
        ok, bad, ignored = map(int, re.search(r"(\d+) passed; (\d+) failed; (\d+) ignored", out).groups())
        assert ok and not bad
        return {"passed": ok, "ignored": ignored}

    def emulated(self, chosen, work):
        elf = work / f"emu-{label(chosen)}"
        shutil.copy(cargo_build(ROOT / "stm32u5", "emu", [f for f in features(chosen) if f != "mldsa"], work / "emu", "emu"), elf)
        run([sys.executable, "tools/sign-firmware.py", elf], cwd=ROOT)
        env = os.environ | {"EMU_ELF": str(elf), "HSM_MODULES": label(chosen)}
        out = run([sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", "tests"], cwd=ROOT / "stm32u5", env=env)
        elf.unlink()
        last = out.strip().splitlines()[-1]
        count = {k: int(n) for n, k in re.findall(r"(\d+) (passed|skipped|failed|error)", last)}
        assert count.get("passed") and not count.get("failed") and not count.get("error"), last
        return {"passed": count["passed"], "skipped": count.get("skipped", 0)}

    def one(self, chosen):
        work, r = self.folder(), {"modules": list(chosen)}
        for name, f in [("unit-v3", lambda: self.unit("v3", chosen, work)), ("unit-v5", lambda: self.unit("v5", chosen, work)),
                        ("emulated", lambda: self.emulated(chosen, work))]:
            try:
                r[name] = f()
            except (RuntimeError, AssertionError) as e:
                r[name] = {"failed": str(e)}
            print(f"{label(chosen)} {name}: {r[name]}", flush=True)
        return r


def test(a):
    clean = not run(["git", "status", "--porcelain"], cwd=ROOT).strip()
    if not clean and os.environ.get("ALLOW_DIRTY") != "1":
        sys.exit("commit your changes first")
    wanted = [ordered(s.split("+") if s != "base" else []) for s in a.only or []] or [*choices("release"), max(choices("bench", True), key=len)]
    t = Tester()
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        results = list(pool.map(t.one, wanted))
    bad = [label(r["modules"]) for r in results if any("failed" in v for v in r.values() if isinstance(v, dict))]
    pathlib.Path(a.out).write_text(json.dumps({"commit": run(["git", "rev-parse", "HEAD"], cwd=ROOT).strip(), "clean": clean, "results": results}, indent=1) + "\n")
    if bad:
        sys.exit("failed: " + ", ".join(bad))
    print(f"{len(results)} choices passed")


# ─── Command line ────────────────────────────────────────────────────────────

def list_all():
    for i, m in MODULES.items():
        print(f"{i:12} {m['name']:26} {'always there' if m.get('always') else 'switched off' if m.get('off') else 'only on ' + m['only'] if m.get('only') else m['about']}")
    print("\nPresets:", *(f"  {i:12} {p['name']}: {label(p['modules'])}" for i, p in PRESETS.items()), sep="\n")
    print("\nBoards:", *(f"  {i:12} {b['name']}, {b['chip']}" for i, b in BOARDS.items()), sep="\n")


def show(a):
    chosen = ordered(PRESETS[a.preset]["modules"] if a.preset else a.modules)
    if p := problems(chosen):
        sys.exit("; ".join(p))
    print("features:", ",".join([BOARDS[a.board]["feature"], *features(chosen)]))
    print("room for keys with certificates:", key_room(a.board, chosen))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list")
    sub.add_parser("check")
    s = sub.add_parser("show")
    s.add_argument("board", choices=BOARDS)
    s.add_argument("modules", nargs="*")
    s.add_argument("--preset", choices=PRESETS)
    b = sub.add_parser("build")
    b.add_argument("out")
    b.add_argument("--board", action="append", choices=BOARDS)
    b.add_argument("--kind", action="append", choices=KINDS)
    b.add_argument("--only", action="append", metavar="MODULES", help="such as rsa+piv, or base")
    b.add_argument("--jobs", type=int, default=2)
    b.add_argument("--picotool", default=os.environ.get("PICOTOOL", "picotool"))
    t = sub.add_parser("test")
    t.add_argument("out")
    t.add_argument("--only", action="append", metavar="MODULES")
    t.add_argument("--jobs", type=int, default=3, help="not more than processors: each idle emulated board uses one")
    a = p.parse_args()
    {"list": lambda: list_all(), "check": check, "show": lambda: show(a), "build": lambda: build(a), "test": lambda: test(a)}[a.cmd]()


if __name__ == "__main__":
    main()
