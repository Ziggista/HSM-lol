#!/usr/bin/env python3
"""The three memory chips of a family 6 ball board: how worn they are, what
lies where, what happened, and what to do about it.

  hsm-flash.py health                     how the chips are, and what to do
  hsm-flash.py map                        what lies where now, and how worn it is
  hsm-flash.py map --chip a --sector 300  one sector, now and in the older maps
  hsm-flash.py map --since 3              what moved or wore since map 3
  hsm-flash.py history                    each record, newest last
  hsm-flash.py plan firmware.bin          what installing this image would do
  hsm-flash.py save DIR                   keep the records as files

Without files it asks the box over USB, needs no PIN, and the box needs
firmware that keeps these records.  With files it needs no box:

  hsm-flash.py health --flash w25.bin --backup-a a.bin --backup-b b.bin

Each file is a chip read out from its start, or what `save` wrote.  One is
enough: every chip has the records about all three.

`health` and `plan` end with 0 when all is well, 3 when you should plan
something, 4 when you should act now; `--json` is for programs, with the
field names of the OCP Datacenter NVMe SSD Specification.

It only reads.  The records are advice: whoever opens the box can change them.
The format, the limits and what the words mean:
https://github.com/Ziggista/HSM-lol/blob/main/product/storage-tracking.md
"""
import argparse
import importlib.util
import json
import pathlib
import sys

import hsm_health as hh

try:
    import first_load       # puts the first firmware onto a new board
except ModuleNotFoundError as e:
    if e.name != "first_load":
        raise
    first_load = None

LETTERS = {"flash": 0, "a": 1, "b": 2}
STEP = 2048
EXIT = {hh.GOOD: 0, hh.NOTE: 0, hh.PLAN: 3, hh.NOW: 4}


# ─── Where the records come from ─────────────────────────────────────────────

def tool(name):
    """mldsa-ca.py finds the boards and talks to them."""
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), pathlib.Path(__file__).with_name(name + ".py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def box_copies(transmit):
    """For Log.read: the three chips of a box; None for one that doesn't answer."""
    def ask(chip, at, n):
        data = at.to_bytes(4, "big") + n.to_bytes(2, "big")
        out, sw = transmit(bytes([0x80, 0x54, 0x6D, chip, 0, 0, len(data)]) + data + b"\0\0")
        if sw in (0x6D00, 0x6A86, 0x6A81):
            raise SystemExit("this box keeps no health records: another board, or firmware from before them")
        if sw == 0x6F5F:
            raise SystemExit("the device failed its self-test and refuses everything; try `mldsa-ca.py status`")
        return out if sw == 0x9000 and len(out) == n else None

    def reader(chip):
        def read(at, n):
            # A sector that can't be read leaves a gap; the other chips fill it.
            return b"".join(ask(chip, at + i, min(STEP, n - i)) or b"\xff" * min(STEP, n - i) for i in range(0, n, STEP))
        return read

    return [reader(c) if ask(c, 0, 16) else None for c in range(3)]


def copies(a):
    files = (a.flash, a.backup_a, a.backup_b)
    if any(files):
        return [hh.dump(f) if f else None for f in files]
    hsm = tool("mldsa-ca").connect(a.serial, a.reader)
    return box_copies(hsm._transmit)


# ─── Output ──────────────────────────────────────────────────────────────────

def table(rows):
    wide = [max(len(str(r[i])) for r in rows) for i in range(len(rows[0]))]
    for r in rows:
        print("  ".join(str(v).ljust(w) if i == 0 else str(v).rjust(w) for i, (v, w) in enumerate(zip(r, wide))).rstrip())


def say_advice(items):
    if hh.worst(items) < hh.PLAN:
        print("\nAll well. Nothing to do.")
    for level, chip, text in items:
        print(f"\n{hh.LEVELS[level].upper()}: " + (f"{hh.CHIPS[chip]}: " if chip is not None else "") + text)


def years(y):
    return "not known yet" if y is None else "over 100" if y > 100 else f"{y:.0f}" if y >= 10 else f"{y:.1f}"


def health(a):
    log = hh.Log.read(copies(a))
    items = hh.advice(log)
    if a.json:
        print(json.dumps(as_json(log, items), indent=2))
        return EXIT[hh.worst(items)]
    new = log.newest
    if new:
        k = new.chips
        print(f"Record {new.number} of {new.when}" + (" UTC" if new.utc else "")
              + f"; the box was on {new.minutes // 60} hours in {new.starts} starts\n")
        per = lambda f: [f(c, x) for c, x in enumerate(k)]
        state = lambda x: "no answer" if not x.state & hh.ANSWERS else "behind" if not x.state & hh.STORE_OK else \
            "firmware wrong" if not x.state & hh.FIRMWARE_OK else "whole"
        table([["", *hh.CHIPS],
               ["Copy", *per(lambda c, x: state(x))],
               ["Life used", *per(lambda c, x: f"{x.used}%")],
               ["Spare places left", *per(lambda c, x: f"{x.spare}%")],
               ["Erase cycles, most worn sector", *per(lambda c, x: f"{x.most:,}")],
               ["Erase cycles, mean", *per(lambda c, x: f"{x.mean:,}")],
               ["Promised by the maker", *(f"{n:,}" for n in hh.ENDURANCE)],
               ["Years left at this pace", *per(lambda c, x: years(hh.years_left(log, c)))],
               ["Sectors that failed", *per(lambda c, x: x.bad)],
               *([e.capitalize(), *per(lambda c, x: x.events[i])] for i, e in enumerate(hh.EVENTS)),
               ["Places put right", *per(lambda c, x: x.mended)],
               ["Erase time, mean (ms)", *per(lambda c, x: x.erase_ms or "-")],
               ["Erase time, slowest (ms)", *per(lambda c, x: x.slowest_ms or "-")],
               ["Written (MB)", *per(lambda c, x: f"{x.pages * hh.MEDIA_UNIT[c] / 1e6:.1f}")]])
    say_advice(items)
    return EXIT[hh.worst(items)]


def as_json(log, items):
    """OCP's names (log page C0h), NVMe's (02h), and ours for the rest.
    None: these chips or this firmware can't tell."""
    new, out = log.newest, []
    for c, k in enumerate(new.chips if new else ()):
        _, m = log.map()
        cycles = [e.cycles for e in m[c]] if m else None
        out.append({
            "chip": hh.CHIPS[c], "part": hh.PARTS_OF[c],
            "nvme_smart_health_information_log": {
                "critical_warning": k.warning, "available_spare": k.spare,
                "available_spare_threshold": hh.SPARE_NOW, "percentage_used": k.used,
                "media_errors": k.events[hh.WRONG] + k.events[hh.THREE_BITS],
                "power_cycles": new.starts, "power_on_hours": new.minutes // 60, "temperature": None},
            "ocp_smart_health_information_extended": {
                "Physical Media Units Written": k.pages * hh.MEDIA_UNIT[c],
                "Physical Media Units Read": None,
                "Bad User NAND Blocks": {"raw": k.bad, "normalized": k.spare},
                "Bad System NAND Blocks": None,
                "XOR Recovery Count": k.mended,
                "Uncorrectable Read Error Count": k.events[hh.WRONG] + k.events[hh.THREE_BITS],
                "Soft ECC Error Count": k.events[hh.ONE_BIT] + k.events[hh.TWO_BITS] if c else None,
                "System Data % Used": None,
                "User Data Erase Counts": {"maximum": k.most, "minimum": min(cycles) if cycles else None},
                "Percent Free Blocks": k.spare,
                "NAND Avg Erase Count": k.mean,
                "Incomplete Shutdowns": None,
                "Power State Change Count": None},
            "hsm": {
                "answers": bool(k.state & hh.ANSWERS), "key_store_whole": bool(k.state & hh.STORE_OK),
                "firmware_whole": bool(k.state & hh.FIRMWARE_OK), "promised_cycles": hh.ENDURANCE[c],
                "most_worn_sector": k.worst, "erases": k.erases,
                "events": dict(zip(hh.EVENTS, k.events)), "erase_ms": k.erase_ms or None,
                "slowest_erase_ms": k.slowest_ms or None, "counts_since_record": k.since,
                "newest_record_held": log.held[c], "years_left": hh.years_left(log, c),
                "erases_not_counted_estimate": hh.uncounted(log, c)}})
    return {"format": "pico2hsm storage health 1", "record": new and new.number, "utc": new and new.utc or None,
            "backup_lock": new and new.locked, "changes_not_counted": new and new.missed,
            "chips": out, "advice": [{"level": hh.LEVELS[v], "chip": None if c is None else hh.CHIPS[c], "text": t}
                                     for v, c, t in items]}


def map_(a):
    log = hh.Log.read(copies(a))
    try:
        number, m = log.map(a.number)
        old = log.map(a.since)[1] if a.since is not None else None
    except LookupError as e:
        raise SystemExit(str(e))
    if not m:
        raise SystemExit("no map yet: the box writes the first a few minutes after its first start with a key store")
    chips = range(3) if a.chip is None else [LETTERS[a.chip]]
    if a.sector is not None:
        return one_sector(log, chips, a.sector)
    if old:
        return changes(log, a.since, number, old, m, chips)
    utc = log.map_utc[number]
    print(f"Map {number}" + (f" of {hh.dt.datetime.fromtimestamp(utc, hh.dt.timezone.utc):%Y-%m-%d %H:%M} UTC" if utc else "")
          + f"; older ones: {hh.ranges(n for n in log.maps if n != number) or 'none'}")
    seen = set()
    for c in chips:
        most = max(e.cycles for e in m[c])
        print(f"\n{hh.CHIPS[c]}: what lies where (64 sectors, 256 KB, a line){'':8}wear, 9 = {most:,} cycles")
        for s in range(0, len(m[c]), 64):
            row = m[c][s:s + 64]
            seen |= {e.role >> 12 for e in row}
            what = "".join("!" if e.failures else hh.ROLES.get(e.role >> 12, "??")[1] for e in row)
            wear = "".join("!" if e.failures else "." if not e.cycles else str(min(9, e.cycles * 9 // most)) for e in row)
            print(f"{s:5} {what}  {wear}")
    print("\n" + ", ".join(f"{hh.ROLES[k][1]} {hh.ROLES[k][0]}" for k in sorted(seen) if k in hh.ROLES) + ", ! failed before")
    rows = [["", "sectors", "cycles, mean", "cycles, most"]]
    for c in chips:
        for k in sorted({e.role >> 12 for e in m[c]}):
            these = [e.cycles for e in m[c] if e.role >> 12 == k]
            rows.append([f"{hh.CHIPS[c]}: {hh.ROLES.get(k, ('?',))[0]}", len(these), f"{sum(these) / len(these):,.1f}", f"{max(these):,}"])
    print()
    table(rows)
    return 0


def one_sector(log, chips, s):
    rows = [["map", "chip", "cycles", "slowest erase" if list(chips) == [0] else "erase / corrected", "failed", "wrong", "holds"]]
    for n in sorted(log.maps):
        for c in chips:
            if not log.maps[n][c]:
                continue
            if not 0 <= s < len(log.maps[n][c]):
                if len(chips) > 1:
                    continue
                raise SystemExit(f"sectors 0 to {hh.MAPPED[c] - 1} of the {hh.CHIPS[c]} are in the map")
            e = log.maps[n][c][s]
            rows.append([n, hh.CHIPS[c], f"{e.cycles:,}", f"{e.extra * 2} ms" if c == 0 else e.extra, e.failures, e.wrong, hh.role_name(e.role)])
    table(rows)
    return 0


def changes(log, was, now, old, new, chips):
    for c in chips:
        print(f"{hh.CHIPS[c]}, from map {was} to {now}:")
        both = list(enumerate(zip(old[c], new[c])))
        moved = [s for s, (x, y) in both if x.role != y.role]
        wore = sum(y.cycles - x.cycles for _, (x, y) in both if y.cycles > x.cycles)
        bad = [s for s, (x, y) in both if y.failures > x.failures]
        print(f"  {wore:,} erase cycles; {len(moved)} sectors hold something else now" + (f"; newly failed: {hh.ranges(bad)}" if bad else ""))
        for s in moved[:a_few]:
            print(f"  {s:5}  {hh.role_name(old[c][s].role)}  ->  {hh.role_name(new[c][s].role)}")
        if len(moved) > a_few:
            print(f"         and {len(moved) - a_few} more")
    return 0


a_few = 20


def history(a):
    log = hh.Log.read(copies(a), with_maps=False)
    pages = log.history()
    if not pages:
        raise SystemExit("no records yet")
    chips = range(3) if a.chip is None else [LETTERS[a.chip]]
    if a.json:
        print(json.dumps([hh.dataclasses.asdict(p) for p in pages], indent=2))
        return 0
    shown = pages[-a.last:] if a.last else pages
    before = pages[-len(shown) - 1] if len(shown) < len(pages) else None
    for p in shown:
        head = f"{p.number:5}  {p.when:16}  state {p.state}"
        if before and p.firmware != before.firmware:
            head += f"  FIRMWARE {before.firmware} -> {p.firmware}"
        if p.locked and not (before and before.locked):
            head += "  BACKUPS LOCKED"
        if before and before.locked and not p.locked:
            head += "  backups unlocked"
        if before and p.missed > before.missed:
            head += f"  {p.missed - before.missed} changes not counted"
        print(head)
        for c in chips:
            k, old = p.chips[c], before and before.chips[c]
            words = []
            if old and k.since != old.since:
                words.append("NEW CHIP")
            for bit, good, bad in ((hh.ANSWERS, "answers again", "NO ANSWER"), (hh.STORE_OK, "key store up to date", "KEY STORE BEHIND"),
                                   (hh.FIRMWARE_OK, "firmware right", "FIRMWARE WRONG")):
                if old and (k.state ^ old.state) & bit:
                    words.append(good if k.state & bit else bad)
                if not k.state & hh.ANSWERS:
                    break
            words += [f"{hh.EVENTS[e]} at sector {s}" for chip, e, s in p.notes if chip == c]
            erases = k.erases - (old.erases if old and k.since == old.since else 0)
            slow = f", {k.erase_ms} ms each" if k.erase_ms and c == 0 else ""
            print(f"       {hh.CHIPS[c]:11}  {k.used:3}% used  {erases:+6} erases{slow}" + "".join(f"; {w}" for w in words))
        before = p
    return 0


def plan(a):
    image = pathlib.Path(a.image).read_bytes()
    log = None if a.no_records else hh.Log.read(copies(a))
    p = hh.plan_image(image, log)
    if a.json:
        print(json.dumps({"level": hh.LEVELS[p.level], "security": p.security, "release": p.release, "sectors": p.sectors,
                          "lines": [{"level": hh.LEVELS[v], "text": t} for v, t in p.lines]}, indent=2))
        return EXIT[p.level]
    if p.release:
        print(f"Release {p.release}, security version {p.security}, {len(image):,} bytes\n")
    for level, text in p.lines:
        print(("  " if level == hh.GOOD else f"{hh.LEVELS[level].upper()}: ") + text)
    print("\n" + {hh.NOW: "Don't install it until that is solved.", hh.PLAN: "It can go on; mind the lines above."}
          .get(p.level, "Nothing speaks against it."))
    print("Nothing was written, and the signature wasn't checked: the box does that.")
    return EXIT[p.level]


def save(a):
    out = pathlib.Path(a.dir)
    out.mkdir(parents=True, exist_ok=True)
    for name, read in zip(("flash", "backup-a", "backup-b"), copies(a)):
        if read is None:
            print(f"{name}: no answer")
            continue
        with open(out / f"{name}.health", "xb") as f:
            f.write(read(0, hh.LOG_BYTES))
        print(f"{out / name}.health")
    return 0


def commands(sub):
    def cmd(name, run, text, source=True):
        p = sub.add_parser(name, help=text, description=text)
        p.set_defaults(run=run)
        if source:
            p.add_argument("--serial", help="this box (see `mldsa-ca.py boards`)")
            p.add_argument("--reader", help="this smart-card reader")
            for f in ("flash", "backup-a", "backup-b"):
                p.add_argument(f"--{f}", metavar="FILE", help="read from the chip" if f == "flash" else "the same")
        return p

    cmd("health", health, "how the chips are, and what to do").add_argument("--json", action="store_true")
    p = cmd("map", map_, "what lies where, and how worn it is")
    p.add_argument("--chip", choices=LETTERS)
    p.add_argument("--number", type=int, help="an older map")
    p.add_argument("--since", type=int, metavar="NUMBER", help="what changed since that map")
    p.add_argument("--sector", type=int, help="one sector through all maps")
    p = cmd("history", history, "what was recorded, newest last")
    p.add_argument("--chip", choices=LETTERS)
    p.add_argument("--last", type=int, metavar="N", help="only the newest N")
    p.add_argument("--json", action="store_true")
    p = cmd("plan", plan, "what installing a firmware image would do")
    p.add_argument("image")
    p.add_argument("--no-records", action="store_true", help="look only at the image")
    p.add_argument("--json", action="store_true")
    cmd("save", save, "keep the records as files").add_argument("dir")
    if first_load:
        first_load.add_command(sub)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands(parser.add_subparsers(required=True, metavar="COMMAND"))
    args = parser.parse_args(argv)
    try:
        return args.run(args)
    except (OSError, ValueError) as e:
        raise SystemExit(str(e))


if __name__ == "__main__":
    sys.exit(main())
